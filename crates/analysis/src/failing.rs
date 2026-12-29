//! A request that fails for a short moment again and again, with the same time between.

use std::ops::Range;

use redthread_core::{Clue, Confidence, Millis, SampleOf, Seen, TimeWindow, Timestamp};

use crate::codes::Codes;
use crate::limits::{
    FAIL_APART, FAIL_BURSTS, FAIL_GAP, FAIL_INSIDE, FAIL_LEAST, FAIL_LONGEST, FAIL_SHORT,
    FAIL_SURE, FAIL_SURER, SPIKE_OFF,
};
use crate::run::BUCKET;
use crate::series::Grid;

/// When a request failed, in buckets.
struct Bursts {
    at: Vec<Range<usize>>,
    failures: u64,
}

/// The bursts of one request, when they come back regularly. `failed` has the buckets with
/// failures, in order.
fn regular(failed: &[(usize, u64)]) -> Option<Bursts> {
    let mut bursts: Vec<(Range<usize>, u64)> = Vec::new();
    for &(at, failures) in failed {
        match bursts.last_mut() {
            Some((burst, all)) if at < burst.end + FAIL_APART => {
                burst.end = at + 1;
                *all += failures;
            }
            _ => bursts.push((at..at + 1, failures)),
        }
    }
    let all: u64 = failed.iter().map(|(_, failures)| failures).sum();
    bursts.retain(|(burst, failures)| burst.len() <= FAIL_LONGEST && *failures >= FAIL_LEAST);
    let failures: u64 = bursts.iter().map(|(_, failures)| failures).sum();
    // Failures at any other time say that it isn't about these moments.
    if bursts.len() < FAIL_BURSTS || (failures as f64) < all as f64 * FAIL_INSIDE {
        return None;
    }
    let at: Vec<Range<usize>> = bursts.into_iter().map(|(burst, _)| burst).collect();
    let (shortest, middle, longest) = gaps(&at)?;
    let off = (middle as f64 * SPIKE_OFF).max(1.0);
    let is_regular = (middle - shortest).max(longest - middle) as f64 <= off;
    let is_short = at.iter().all(|one| one.len() * FAIL_SHORT <= shortest);
    (is_regular && is_short && shortest >= FAIL_GAP).then_some(Bursts { at, failures })
}

/// From the beginning of one to the next: the shortest, the middle one and the longest.
fn gaps(bursts: &[Range<usize>]) -> Option<(usize, usize, usize)> {
    let gaps = bursts.windows(2).map(|pair| pair[1].start - pair[0].start);
    let mut gaps: Vec<usize> = gaps.collect();
    gaps.sort_unstable();
    Some((*gaps.first()?, gaps[gaps.len() / 2], *gaps.last()?))
}

/// Of the request with the most failures in such moments, as far as they don't go back to another
/// one. `level` has the buckets that count.
pub(crate) fn clue(codes: &Codes, grid: &Grid, level: &[usize]) -> Option<Clue> {
    let found = codes.failed().filter_map(|(of, failed)| {
        let failed = failed
            .into_iter()
            .filter(|(at, _)| level.binary_search(at).is_ok());
        let failed: Vec<(usize, u64)> = failed.collect();
        Some((of, regular(&failed)?))
    });
    // By its name when several have as many, or the same run could say something else each time.
    let (of, bursts): (&SampleOf, Bursts) =
        found.max_by(|(a, one), (b, other)| (one.failures, b).cmp(&(other.failures, a)))?;
    let (shortest, _, longest) = gaps(&bursts.at)?;
    let millis = |buckets: usize| Millis(buckets as u64 * BUCKET as u64);
    let at: Vec<Timestamp> = bursts.at.iter().map(|one| grid.at(one.start)).collect();
    Some(Clue {
        window: TimeWindow::new(*at.first()?, grid.at(bursts.at.last()?.end)).ok(),
        confidence: match bursts.at.len() {
            FAIL_SURER.. => Confidence::High,
            FAIL_SURE.. => Confidence::Medium,
            _ => Confidence::Low,
        },
        seen: Seen::FailureRhythm {
            of: of.clone(),
            shortest: millis(shortest),
            longest: millis(longest),
            at,
            failures: bursts.failures,
            codes: codes.within(of, &bursts.at),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_regular(starts: &[usize]) -> bool {
        let failed = starts.iter().flat_map(|&at| [(at, 4), (at + 1, 2)]);
        regular(&failed.collect::<Vec<_>>()).is_some()
    }

    #[test]
    fn three_moments_with_the_same_gap_are_regular() {
        assert!(is_regular(&[10, 52, 94]));
        assert!(is_regular(&[10, 53, 93]));
        assert!(!is_regular(&[10, 52]));
        assert!(!is_regular(&[10, 30, 94]));
    }

    #[test]
    fn long_moments_close_together_are_not_regular() {
        let failed = [2, 10, 18].map(|at| [(at, 2), (at + 1, 1), (at + 2, 2)]);
        assert!(regular(&failed.concat()).is_none());
        let failed = [2, 14, 26].map(|at| [(at, 2), (at + 1, 1), (at + 2, 2)]);
        assert!(regular(&failed.concat()).is_some());
    }

    #[test]
    fn failures_at_other_times_too_are_not_about_these_moments() {
        let between = (12..50).step_by(4).map(|at| (at, 1));
        let failed = [(10, 6)].into_iter().chain(between);
        let failed: Vec<_> = failed.chain([(52, 6), (94, 6)]).collect();
        assert!(regular(&failed).is_none());
    }
}
