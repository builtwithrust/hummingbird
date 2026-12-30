use chrono::Duration;
use serde::{Deserialize, Serialize};

/// Approximate calendar spans in minutes (30d / 180d / 365d).
pub const MINUTES_PER_MONTH: i32 = 30 * 24 * 60;
pub const MINUTES_PER_SIX_MONTHS: i32 = 180 * 24 * 60;
pub const MINUTES_PER_YEAR: i32 = 365 * 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(i32)]
pub enum ChartRange {
    OneMinute = 1,
    FiveMinutes = 5,
    TenMinutes = 10,
    FifteenMinutes = 15,
    OneHour = 60,
    TwoHours = 120,
    FourHours = 240,
    EightHours = 480,
    OneDay = 1440,
    SevenDays = 10080,
    OneMonth = MINUTES_PER_MONTH,
    SixMonths = MINUTES_PER_SIX_MONTHS,
    OneYear = MINUTES_PER_YEAR,
}

impl ChartRange {
    pub const ALL: [ChartRange; 13] = [
        Self::OneMinute,
        Self::FiveMinutes,
        Self::TenMinutes,
        Self::FifteenMinutes,
        Self::OneHour,
        Self::TwoHours,
        Self::FourHours,
        Self::EightHours,
        Self::OneDay,
        Self::SevenDays,
        Self::OneMonth,
        Self::SixMonths,
        Self::OneYear,
    ];

    pub fn minutes(self) -> i32 {
        self as i32
    }

    pub fn to_duration(self) -> Duration {
        Duration::minutes(self.minutes() as i64)
    }

    pub fn display(self) -> &'static str {
        match self {
            Self::OneMinute => "1min",
            Self::FiveMinutes => "5min",
            Self::TenMinutes => "10min",
            Self::FifteenMinutes => "15min",
            Self::OneHour => "1h",
            Self::TwoHours => "2h",
            Self::FourHours => "4h",
            Self::EightHours => "8h",
            Self::OneDay => "1d",
            Self::SevenDays => "7d",
            Self::OneMonth => "1mo",
            Self::SixMonths => "6mo",
            Self::OneYear => "1y",
        }
    }

    pub fn max_points(self) -> usize {
        max_points_for_minutes(self.minutes())
    }
}

pub fn max_points_for_minutes(minutes: i32) -> usize {
    let span = chrono::Duration::minutes(minutes as i64);
    if span <= chrono::Duration::minutes(15) {
        1500
    } else if span <= chrono::Duration::hours(1) {
        800
    } else if span <= chrono::Duration::hours(4) {
        480
    } else if span <= chrono::Duration::hours(8) {
        400
    } else if span <= chrono::Duration::days(1) {
        360
    } else if span <= chrono::Duration::days(7) {
        400
    } else if span <= chrono::Duration::days(31) {
        500
    } else if span <= chrono::Duration::days(186) {
        540
    } else {
        600
    }
}
