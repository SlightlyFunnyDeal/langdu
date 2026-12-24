//! How fast a clip is played: half speed to double, a quarter at a time.

/// Quarters of the speed a voice made a clip at, which is what keeps the
/// steps exact where a float would not.
const QUARTERS: f64 = 4.0;

/// The slowest, the one a voice speaks at, and the fastest, in quarters.
const SLOWEST: u8 = 2;
const AS_MADE: u8 = 4;
const FASTEST: u8 = 8;

/// A speed a clip can be played at: 0.5×, 0.75×, 1×, 1.25×, 1.5×, 1.75×
/// or 2×. The file holds it as the number (`speed = 1.25`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Speed(u8);

impl Default for Speed {
    fn default() -> Self {
        Self(AS_MADE)
    }
}

impl Speed {
    /// The speed `factor` names, where it is one of the steps.
    #[must_use]
    pub fn of(factor: f64) -> Option<Self> {
        let quarters = factor * QUARTERS;
        let is_step = quarters.fract() == 0.0
            && (f64::from(SLOWEST)..=f64::from(FASTEST)).contains(&quarters);
        is_step.then_some(Self(quarters as u8))
    }

    /// What a clip's length is divided by.
    #[must_use]
    pub fn factor(self) -> f32 {
        f32::from(self.0) / QUARTERS as f32
    }

    /// The step above where `is_faster`, and below otherwise, unless this
    /// is the last step that way.
    #[must_use]
    pub const fn stepped(self, is_faster: bool) -> Option<Self> {
        match is_faster {
            true if self.0 < FASTEST => Some(Self(self.0 + 1)),
            false if self.0 > SLOWEST => Some(Self(self.0 - 1)),
            _ => None,
        }
    }

    /// How a reader is shown it: `0.5×`, `1×`, `1.25×`.
    #[must_use]
    pub fn label(self) -> String {
        format!("{}×", self.factor())
    }
}

#[cfg(test)]
mod tests {
    use super::Speed;

    #[test]
    fn the_steps_are_quarters_from_a_half_to_two() {
        for step in [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0] {
            assert!(Speed::of(step).is_some(), "{step}");
        }
        for off in [0.25, 1.3, 2.25, 3.0, -1.0, f64::NAN] {
            assert_eq!(Speed::of(off), None, "{off}");
        }
        assert_eq!(Speed::default(), Speed::of(1.0).expect("a step"));
    }

    #[test]
    fn stepping_stops_at_either_end() {
        let slowest = Speed::of(0.5).expect("a step");
        let fastest = Speed::of(2.0).expect("a step");
        assert_eq!(slowest.stepped(false), None);
        assert_eq!(fastest.stepped(true), None);
        assert_eq!(Speed::default().stepped(true), Speed::of(1.25));
        assert_eq!(Speed::default().stepped(false), Speed::of(0.75));
    }

    #[test]
    fn a_speed_is_shown_as_its_number_and_a_times_sign() {
        let shown = |factor| Speed::of(factor).expect("a step").label();
        assert_eq!(shown(0.5), "0.5×");
        assert_eq!(shown(1.0), "1×");
        assert_eq!(shown(1.75), "1.75×");
        assert_eq!(shown(2.0), "2×");
    }
}
