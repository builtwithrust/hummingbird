use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(i32)]
pub enum BackupFrequency {
    #[default]
    Off = 0,
    Daily = 1,
    Weekly = 2,
}

impl BackupFrequency {
    pub const ALL: [BackupFrequency; 3] = [Self::Off, Self::Daily, Self::Weekly];

    pub fn display(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
        }
    }
}
