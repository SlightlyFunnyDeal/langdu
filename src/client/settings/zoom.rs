//! How large the window draws its text: a few fixed sizes, since each size
//! a face is drawn at builds glyph atlases of its own.

/// Every size, in logical pixels to the em.
const SIZES: [u8; 8] = [12, 14, 16, 18, 20, 24, 28, 32];

/// Where in [`SIZES`] a window starts.
const STARTING: usize = 2;

/// A size the window draws its text at. The file holds it as the pixel
/// size (`zoom = 18`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zoom(usize);

impl Default for Zoom {
    fn default() -> Self {
        Self(STARTING)
    }
}

impl Zoom {
    /// The size `pixels` names, where it is one of the steps.
    #[must_use]
    pub fn of(pixels: i64) -> Option<Self> {
        SIZES
            .iter()
            .position(|size| i64::from(*size) == pixels)
            .map(Self)
    }

    /// Logical pixels to the em.
    #[must_use]
    pub const fn pixels(self) -> u8 {
        SIZES[self.0]
    }

    /// The step above where `is_larger`, and below otherwise, unless this
    /// is the last step that way.
    #[must_use]
    pub const fn stepped(self, is_larger: bool) -> Option<Self> {
        match is_larger {
            true if self.0 + 1 < SIZES.len() => Some(Self(self.0 + 1)),
            false if self.0 > 0 => Some(Self(self.0 - 1)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Zoom;

    #[test]
    fn only_the_steps_are_sizes() {
        assert_eq!(Zoom::of(16), Some(Zoom::default()));
        assert_eq!(Zoom::of(17), None);
        assert_eq!(Zoom::of(-16), None);
    }

    /// Stepping stops at either end rather than wrapping round.
    #[test]
    fn a_step_past_either_end_is_none() {
        let smallest = Zoom::of(12).expect("a step");
        let largest = Zoom::of(32).expect("a step");

        assert_eq!(smallest.stepped(false), None);
        assert_eq!(largest.stepped(true), None);
        assert_eq!(smallest.stepped(true).map(Zoom::pixels), Some(14));
    }
}
