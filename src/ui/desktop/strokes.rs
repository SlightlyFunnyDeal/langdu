//! Box drawing and block elements drawn as rectangles rather than glyphs:
//! the face draws them a whole em wide where the grid gives them half,
//! so a frame set in the face would spill across its neighbours. Terminals
//! draw them themselves for the same reason.

use bevy_math::Vec2;

/// A rectangle within a cell, in cells from its top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub at: Vec2,
    pub size: Vec2,
    pub paint: Paint,
}

/// What a stroke's rectangle is drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    /// Filled in the cell's foreground.
    Ink,
    /// Filled in its background.
    Ground,
    /// Not filled, but lined in the foreground along two of its sides.
    Turn(Turn),
}

/// A rounded corner: the line runs down one upright side of its stroke
/// and along one level one, and turns where they meet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    /// Whether the turn is at the left of the stroke, not its right.
    pub is_left: bool,
    /// Whether it is at the top, not the foot.
    pub is_top: bool,
    /// The line's weight, as a share of the stroke's width.
    pub weight: f32,
}

/// Which of a box glyph's four arms it draws - left, right, up, down - and
/// whether they are heavy, or turn into each other where they meet.
struct Arms {
    sides: [bool; 4],
    is_heavy: bool,
    is_round: bool,
}

/// A line's weight, as a share of the cell's width.
const LIGHT: f32 = 1.0 / 8.0;

const fn arms_of(glyph: char) -> Option<Arms> {
    let (l, r, u, d, heavy) = match glyph {
        '─' => (true, true, false, false, false),
        '│' => (false, false, true, true, false),
        '┌' | '╭' => (false, true, false, true, false),
        '┐' | '╮' => (true, false, false, true, false),
        '└' | '╰' => (false, true, true, false, false),
        '┘' | '╯' => (true, false, true, false, false),
        '├' => (false, true, true, true, false),
        '┤' => (true, false, true, true, false),
        '┬' => (true, true, false, true, false),
        '┴' => (true, true, true, false, false),
        '┼' => (true, true, true, true, false),
        '━' => (true, true, false, false, true),
        '┃' => (false, false, true, true, true),
        '┏' => (false, true, false, true, true),
        '┓' => (true, false, false, true, true),
        '┗' => (false, true, true, false, true),
        '┛' => (true, false, true, false, true),
        _ => return None,
    };
    Some(Arms {
        sides: [l, r, u, d],
        is_heavy: heavy,
        is_round: matches!(glyph, '╭' | '╮' | '╰' | '╯'),
    })
}

/// What a block element covers of its cell, as shares of it: left, top,
/// width, height.
const fn block_of(glyph: char) -> Option<[f32; 4]> {
    Some(match glyph {
        '█' => [0.0, 0.0, 1.0, 1.0],
        '▀' => [0.0, 0.0, 1.0, 0.5],
        '▄' => [0.0, 0.5, 1.0, 0.5],
        '▌' => [0.0, 0.0, 0.5, 1.0],
        '▐' => [0.5, 0.0, 0.5, 1.0],
        _ => return None,
    })
}

/// `symbol`'s one glyph, if it is a single one.
fn lone_glyph(symbol: &str) -> Option<char> {
    let mut chars = symbol.chars();
    let glyph = chars.next()?;
    chars.next().is_none().then_some(glyph)
}

/// Whether `symbol` is drawn as rectangles rather than set in the face.
pub fn is_stroked(symbol: &str) -> bool {
    lone_glyph(symbol).is_some_and(|glyph| block_of(glyph).is_some() || arms_of(glyph).is_some())
}

/// The rectangles `symbol` is drawn as, if it is one drawn so, in a cell
/// `cell` logical pixels wide and tall.
pub fn strokes(symbol: &str, cell: Vec2) -> Option<Vec<Stroke>> {
    let glyph = lone_glyph(symbol)?;
    block_strokes(glyph).or_else(|| box_strokes(glyph, cell))
}

/// The line under a run `columns` cells wide, as heavy as a light box line
/// and its own weight above the row's foot. A face's own underline is under
/// a pixel at the small sizes, and one between two pixels is not drawn.
pub fn underline(columns: u16, cell: Vec2) -> Stroke {
    let weight = (cell.x * LIGHT).round().max(1.0) / cell.y;
    Stroke {
        at: Vec2::new(0.0, 1.0 - 2.0 * weight),
        size: Vec2::new(f32::from(columns), weight),
        paint: Paint::Ink,
    }
}

/// A block element's rectangle; the upper half block's lower half in the
/// ground, so a picture's two colours a cell both show.
fn block_strokes(glyph: char) -> Option<Vec<Stroke>> {
    let [left, top, width, height] = block_of(glyph)?;
    let mut drawn = vec![Stroke {
        at: Vec2::new(left, top),
        size: Vec2::new(width, height),
        paint: Paint::Ink,
    }];
    if glyph == '▀' {
        drawn.push(Stroke {
            at: Vec2::new(0.0, 0.5),
            size: Vec2::new(1.0, 0.5),
            paint: Paint::Ground,
        });
    }
    Some(drawn)
}

/// A box glyph's arms, each from the cell's middle to its edge, weighed
/// and centred in whole pixels so a line stays sharp, then said in cells.
/// A rounded corner's two are one stroke that turns between them.
fn box_strokes(glyph: char, cell: Vec2) -> Option<Vec<Stroke>> {
    let Arms {
        sides: [left, right, up, down],
        is_heavy,
        is_round,
    } = arms_of(glyph)?;
    let weight = (cell.x * LIGHT * if is_heavy { 2.0 } else { 1.0 })
        .round()
        .max(1.0);
    let middle = (cell / 2.0 - weight / 2.0).round();
    if is_round {
        return Some(vec![turned((right, down), (middle, weight), cell)]);
    }
    let arms = [
        (
            left,
            Vec2::new(0.0, middle.y),
            Vec2::new(middle.x + weight, weight),
        ),
        (right, middle, Vec2::new(cell.x - middle.x, weight)),
        (
            up,
            Vec2::new(middle.x, 0.0),
            Vec2::new(weight, middle.y + weight),
        ),
        (down, middle, Vec2::new(weight, cell.y - middle.y)),
    ];
    let drawn = arms.into_iter().filter(|(is_drawn, ..)| *is_drawn);
    Some(
        drawn
            .map(|(_, at, size)| Stroke {
                at: at / cell,
                size: size / cell,
                paint: Paint::Ink,
            })
            .collect(),
    )
}

/// A rounded corner's one stroke, its arms leaving to the right or the
/// left and down or up of `middle`: the box the two of them reach over.
fn turned((right, down): (bool, bool), (middle, weight): (Vec2, f32), cell: Vec2) -> Stroke {
    let at = Vec2::new(
        if right { middle.x } else { 0.0 },
        if down { middle.y } else { 0.0 },
    );
    let end = Vec2::new(
        if right { cell.x } else { middle.x + weight },
        if down { cell.y } else { middle.y + weight },
    );
    Stroke {
        at: at / cell,
        size: (end - at) / cell,
        paint: Paint::Turn(Turn {
            is_left: right,
            is_top: down,
            weight: weight / (end.x - at.x),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Vec2 = Vec2::new(8.0, 20.0);

    /// A horizontal rule meets the next cell's at both edges, so a run of
    /// them is one unbroken line.
    #[test]
    fn a_rule_spans_its_cell_edge_to_edge() {
        let drawn = strokes("─", CELL).expect("a box glyph");
        let left = drawn
            .iter()
            .map(|stroke| stroke.at.x)
            .fold(f32::MAX, f32::min);
        let right = drawn
            .iter()
            .map(|stroke| stroke.at.x + stroke.size.x)
            .fold(0.0, f32::max);
        assert_eq!((left, right), (0.0, 1.0));
    }

    /// An upper half block is its colour above and the ground's below,
    /// which is how a picture's two pixels share a cell.
    #[test]
    fn an_upper_half_block_is_two_halves() {
        let drawn = strokes("▀", CELL).expect("a block");
        assert_eq!(drawn.len(), 2);
        assert_eq!(
            (drawn[0].paint, drawn[1].paint),
            (Paint::Ink, Paint::Ground)
        );
        assert_eq!(drawn[1].at.y, 0.5);
    }

    /// A rounded corner turns where a square one's arms meet, and reaches
    /// the same two edges its neighbours' lines start at.
    #[test]
    fn a_rounded_corner_turns_where_a_square_one_meets() {
        for (round, square) in [("╭", "┌"), ("╮", "┐"), ("╰", "└"), ("╯", "┘")] {
            let drawn = strokes(round, CELL).expect("a box glyph");
            let [stroke] = drawn[..] else {
                panic!("{round} is drawn as {drawn:?}");
            };
            let arms = strokes(square, CELL).expect("a box glyph");
            assert!(
                arms.iter().all(|arm| arm.paint == Paint::Ink),
                "{square} turns"
            );

            let corner = arms.iter().map(|arm| arm.at).reduce(Vec2::min);
            let end = arms.iter().map(|arm| arm.at + arm.size).reduce(Vec2::max);
            assert_eq!(Some(stroke.at), corner, "{round}");
            assert_eq!(Some(stroke.at + stroke.size), end, "{round}");
            let Paint::Turn(turn) = stroke.paint else {
                panic!("{round} does not turn");
            };
            assert_eq!(
                (turn.is_left, turn.is_top),
                (stroke.at.x > 0.0, stroke.at.y > 0.0),
                "{round} turns at the wrong corner"
            );
        }
    }

    #[test]
    fn text_is_not_stroked() {
        assert!(strokes("a", CELL).is_none());
        assert!(strokes("字", CELL).is_none());
        assert!(strokes("→", CELL).is_none());
    }
}
