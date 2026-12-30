use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(i32)]
pub enum HostStatus {
    #[default]
    Unknown = 0,
    Ok = 1,
    Warning = 2,
    Critical = 3,
    Offline = 4,
}

impl HostStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Ok => "Ok",
            Self::Warning => "Warning",
            Self::Critical => "Critical",
            Self::Offline => "Offline",
        }
    }

    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Ok,
            2 => Self::Warning,
            3 => Self::Critical,
            4 => Self::Offline,
            _ => Self::Unknown,
        }
    }

    /// Sort order: Offline → Critical → Warning → Unknown → Ok.
    pub fn sort_rank(self) -> u8 {
        match self {
            Self::Offline => 0,
            Self::Critical => 1,
            Self::Warning => 2,
            Self::Unknown => 3,
            Self::Ok => 4,
        }
    }
}
