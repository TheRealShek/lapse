use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const OUTPUT_FPS: u32 = 30;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum TimelapseSpeed {
    Detailed30x,
    Smooth60x,
    #[default]
    Recommended120x,
    Compact240x,
}

impl TimelapseSpeed {
    pub const ALL: [Self; 4] = [
        Self::Detailed30x,
        Self::Smooth60x,
        Self::Recommended120x,
        Self::Compact240x,
    ];

    pub const fn multiplier(self) -> u32 {
        match self {
            Self::Detailed30x => 30,
            Self::Smooth60x => 60,
            Self::Recommended120x => 120,
            Self::Compact240x => 240,
        }
    }

    pub fn frame_interval(self) -> Duration {
        Duration::from_secs_f64(self.multiplier() as f64 / OUTPUT_FPS as f64)
    }

    pub fn output_duration(self, real_duration: Duration) -> Duration {
        real_duration.div_f64(self.multiplier() as f64)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Detailed30x => "30× — detailed",
            Self::Smooth60x => "60× — smooth",
            Self::Recommended120x => "120× — recommended",
            Self::Compact240x => "240× — compact",
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or_default()
    }
}

pub fn format_clock(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let hours = seconds / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let seconds = seconds % 60;

    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_hour_at_120x_becomes_thirty_seconds() {
        assert_eq!(
            TimelapseSpeed::Recommended120x.output_duration(Duration::from_secs(3_600)),
            Duration::from_secs(30)
        );
    }

    #[test]
    fn speed_maps_to_the_correct_frame_interval() {
        assert_eq!(
            TimelapseSpeed::Recommended120x.frame_interval(),
            Duration::from_secs(4)
        );
        assert_eq!(
            TimelapseSpeed::Smooth60x.frame_interval(),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn clock_format_handles_long_sessions() {
        assert_eq!(format_clock(Duration::from_secs(3_661)), "01:01:01");
        assert_eq!(format_clock(Duration::from_secs(61)), "01:01");
    }
}
