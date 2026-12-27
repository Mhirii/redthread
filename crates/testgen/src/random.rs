//! Sampling on raw ChaCha output, so no library's algorithm can change the bytes.

use jiff::SignedDuration;
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

/// Spread of the log-normal distribution.
const SIGMA: f64 = 0.25;
/// A latency never exceeds this many times its median.
const CAP: i64 = 4;

pub(crate) struct Random(ChaCha8Rng);

impl Random {
    /// Each stream is independent of the others for the same seed.
    pub(crate) fn new(seed: u64, stream: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        rng.set_stream(stream);
        Self(rng)
    }

    /// A number from 0 to `max`, both included. `max` is small, so the bias doesn't matter.
    pub(crate) fn up_to(&mut self, max: u64) -> u64 {
        self.0.next_u64() % (max + 1)
    }

    pub(crate) fn duration_up_to(&mut self, max: SignedDuration) -> SignedDuration {
        let millis = self.up_to(max.as_millis().unsigned_abs() as u64);
        SignedDuration::from_millis(millis as i64)
    }

    /// Log-normal around `median`, in whole milliseconds, at least one.
    pub(crate) fn latency(&mut self, median: SignedDuration) -> SignedDuration {
        // The sum of twelve uniforms, minus six, is close to a standard normal.
        let sum: u64 = (0..12).map(|_| self.0.next_u64() >> 32).sum();
        let normal = sum as f64 / 4_294_967_296.0 - 6.0;
        let median = median.as_millis() as i64;
        let millis = (median as f64 * exp(SIGMA * normal)).round() as i64;
        SignedDuration::from_millis(millis.clamp(1, median * CAP))
    }
}

/// `f64::exp` may differ between platforms. Addition, multiplication and division don't.
/// Accurate for the small exponents used here.
fn exp(x: f64) -> f64 {
    let mut term = 1.0;
    let mut sum = 1.0;
    for n in 1..24 {
        term *= x / f64::from(n);
        sum += term;
    }
    sum
}
