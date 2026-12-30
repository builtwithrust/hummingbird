use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(i32)]
pub enum ChartTimeMode {
    #[default]
    FollowLive = 0,
    FixedWindow = 1,
}

impl ChartTimeMode {
    pub const ALL: [ChartTimeMode; 2] = [Self::FollowLive, Self::FixedWindow];

    pub fn display(self) -> &'static str {
        match self {
            Self::FollowLive => "Follow live",
            Self::FixedWindow => "Fixed span",
        }
    }

    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::FixedWindow,
            _ => Self::FollowLive,
        }
    }
}
