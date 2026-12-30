use crate::models::{HostStatus, ThresholdSettings};

pub struct StatusClassifier;

impl StatusClassifier {
    pub fn classify(success: bool, round_trip_ms: Option<f64>, thresholds: &ThresholdSettings) -> HostStatus {
        let Some(ms) = round_trip_ms.filter(|_| success) else {
            return HostStatus::Offline;
        };

        if ms <= thresholds.ok_max_ms {
            HostStatus::Ok
        } else if ms <= thresholds.warning_max_ms {
            HostStatus::Warning
        } else if ms <= thresholds.critical_max_ms {
            HostStatus::Critical
        } else {
            HostStatus::Offline
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_bands() {
        let t = ThresholdSettings::default();
        assert_eq!(StatusClassifier::classify(true, Some(40.0), &t), HostStatus::Ok);
        assert_eq!(StatusClassifier::classify(true, Some(80.0), &t), HostStatus::Warning);
        assert_eq!(StatusClassifier::classify(true, Some(200.0), &t), HostStatus::Critical);
        assert_eq!(StatusClassifier::classify(true, Some(300.0), &t), HostStatus::Offline);
        assert_eq!(StatusClassifier::classify(false, None, &t), HostStatus::Offline);
    }
}
