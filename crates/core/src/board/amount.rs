//! Measured numbers. None is a fraction: reading one back can change its last digit.

use serde::{Deserialize, Serialize};

use crate::Millis;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a ratio can't be above 1")]
pub struct RatioAboveOne;

/// From 0 to 1, in millionths.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(try_from = "u32")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Ratio(u32);

impl Ratio {
    const ONE: u32 = 1_000_000;

    pub fn new(millionths: u32) -> Result<Self, RatioAboveOne> {
        if millionths > Self::ONE {
            return Err(RatioAboveOne);
        }
        Ok(Self(millionths))
    }

    pub fn millionths(self) -> u32 {
        self.0
    }
}

impl TryFrom<u32> for Ratio {
    type Error = RatioAboveOne;

    fn try_from(millionths: u32) -> Result<Self, RatioAboveOne> {
        Self::new(millionths)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Amount {
    Time { millis: Millis },
    Share { ratio: Ratio },
    PerSecond { thousandths: u64 },
}

#[cfg(test)]
mod tests {
    use super::Ratio;

    #[test]
    fn a_ratio_is_never_above_one() {
        assert_eq!(Ratio::new(1_000_000).unwrap().millionths(), 1_000_000);
        assert!(Ratio::new(1_000_001).is_err());

        let ratio: Ratio = serde_json::from_str("250000").unwrap();
        assert_eq!(serde_json::to_string(&ratio).unwrap(), "250000");
        assert!(serde_json::from_str::<Ratio>("1000001").is_err());
    }
}
