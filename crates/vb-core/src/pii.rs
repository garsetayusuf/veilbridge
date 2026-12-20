//! Which personal-data hits a sensitivity level keeps: a per-kind minimum
//! confidence, calibrated on the PII lab corpus (`docs/team/pii/`). `standard`, the
//! default, keeps every hit, so the default behavior is unchanged.

use crate::policy::PiiSensitivity;

/// (kind, minimum confidence at `low`, at `high`). The `low` values are where the
/// calibration curve keeps precision 1.0 while dropping the weakest hits (`name`
/// 0.62 keeps 96% of recall, `address` 0.7 keeps 100%); `high` has nothing below the
/// default to admit yet, so it equals `standard`.
const THRESHOLDS: &[(&str, f32, f32)] = &[("name", 0.62, 0.0), ("address", 0.7, 0.0)];

/// The minimum confidence a hit of `kind` needs at `sensitivity`.
pub fn min_confidence(kind: &str, sensitivity: PiiSensitivity) -> f32 {
    let Some((_, low, high)) = THRESHOLDS.iter().find(|(k, _, _)| *k == kind) else { return 0.0 };
    match sensitivity {
        PiiSensitivity::Low => *low,
        PiiSensitivity::Standard => 0.0,
        PiiSensitivity::High => *high,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_follow_the_calibration() {
        use PiiSensitivity::*;
        assert_eq!(min_confidence("name", Standard), 0.0);
        assert_eq!(min_confidence("name", Low), 0.62);
        assert_eq!(min_confidence("address", Low), 0.7);
        assert_eq!(min_confidence("email", Low), 0.0, "identity kinds are not thresholded");
        assert_eq!(min_confidence("name", High), 0.0, "nothing below the default exists yet");
    }
}
