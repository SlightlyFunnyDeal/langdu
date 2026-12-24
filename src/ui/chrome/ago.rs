//! How long ago something was, in the words a list says it in.

use std::borrow::Cow;
use std::time::Duration;

use rust_i18n::t;

/// The lengths a time since is counted in, in seconds.
pub(crate) const MINUTE: u64 = 60;
pub(crate) const HOUR: u64 = 60 * MINUTE;
pub(crate) const DAY: u64 = 24 * HOUR;
const TWO_DAYS: u64 = 2 * DAY;

/// How long `since` was, as a reader says it: minutes, hours, yesterday,
/// or days.
pub(crate) fn ago(since: Duration) -> Cow<'static, str> {
    let seconds = since.as_secs();
    match seconds {
        0..MINUTE => t!("ago.now"),
        MINUTE..HOUR => t!("ago.minutes", count = seconds / MINUTE),
        HOUR..DAY => t!("ago.hours", count = seconds / HOUR),
        DAY..TWO_DAYS => t!("ago.yesterday"),
        _ => t!("ago.days", count = seconds / DAY),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{MINUTE, ago};

    /// A time since is said the way a reader would say it.
    #[test]
    fn how_long_ago_is_said_in_minutes_hours_and_days() {
        crate::common::i18n::set(crate::common::i18n::Locale::ZhHant);
        let said = |seconds: u64| ago(Duration::from_secs(seconds)).into_owned();

        assert_eq!(said(5), "剛才");
        assert_eq!(said(3 * MINUTE), "3 分鐘前");
        assert_eq!(said(2 * 60 * MINUTE), "2 小時前");
        assert_eq!(said(30 * 60 * MINUTE), "昨天");
        assert_eq!(said(5 * 24 * 60 * MINUTE), "5 天前");
    }
}
