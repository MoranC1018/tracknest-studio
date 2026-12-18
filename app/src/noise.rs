//! Learn only the musician's selected room tone. Keep analysis, temporary
//! audition and the resulting source layer separate from real-time playback.
use crate::project::*;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub from: u64,
    pub to: u64,
    pub db: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Render,
    Original,
    Reduced,
    Removed,
}

impl Profile {
    fn validate(self, a: &Asset) -> Result<()> {
        let n = self.to.saturating_sub(self.from);
        if self.to > a.frames || n < u64::from(a.rate).div_ceil(10) || n > u64::from(a.rate) * 10 {
            return Err(
                "Select 0.1 to 10 seconds of background alone on the original input.".into(),
            );
        }
        if !(1..=24).contains(&self.db) {
            return Err("Choose a reduction between 1 and 24 dB.".into());
        }
        Ok(())
    }
}
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err("Noise reduction cancelled. No audio changed.".into());
    }
    Ok(())
}
#[path = "noise_engine.rs"]
mod engine;
pub use engine::process;
#[path = "noise_layer.rs"]
mod layer;
pub use layer::{Layer, Plan, Prepared};

#[cfg(test)]
#[path = "noise_engine_tests.rs"]
mod engine_tests;
