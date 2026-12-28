//! Which time of a run doesn't count in its numbers. Detection never asks.

use redthread_core::{Phase, PhaseKind, TimeWindow, Timestamp};

use crate::run::{down_to_bucket, up_to_bucket};

/// Every bucket that one of these windows touches, in the order of time. The ramp-up always counts,
/// so a window that reaches into it only begins after it.
pub(crate) fn left_out(windows: &[TimeWindow], phases: &[Phase]) -> Vec<TimeWindow> {
    let (Some(first), Some(last)) = (phases.first(), phases.last()) else {
        return Vec::new();
    };
    let begin = match first.kind {
        PhaseKind::RampUp => first.window.end(),
        _ => first.window.start(),
    };
    let cut = windows.iter().filter_map(|window| {
        let start = window.start().max(begin);
        let end = window.end().min(last.window.end());
        (start < end).then(|| {
            (
                down_to_bucket(start.as_millis()),
                up_to_bucket(end.as_millis()),
            )
        })
    });
    let mut cut: Vec<(i64, i64)> = cut.collect();
    cut.sort_unstable();
    let mut whole: Vec<(i64, i64)> = Vec::new();
    for (start, end) in cut {
        match whole.last_mut() {
            Some(before) if start <= before.1 => before.1 = before.1.max(end),
            _ => whole.push((start, end)),
        }
    }
    let at = Timestamp::from_millis;
    let whole = whole.into_iter();
    whole
        .filter_map(|(start, end)| TimeWindow::new(at(start), at(end)).ok())
        .collect()
}

/// Whether the bucket that starts here is one of them.
pub(crate) fn is_left_out(left_out: &[TimeWindow], at: Timestamp) -> bool {
    let mut windows = left_out.iter();
    windows.any(|window| window.start() <= at && at < window.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_buckets_after_the_ramp_up_are_left_out() {
        let window = |start: i64, end: i64| {
            let at = |seconds: i64| Timestamp::from_millis(seconds * 1_000);
            TimeWindow::new(at(start), at(end)).unwrap()
        };
        let phase = |kind, start, end| Phase {
            kind,
            window: window(start, end),
            users: 10,
        };
        let phases = [
            phase(PhaseKind::RampUp, 0, 60),
            phase(PhaseKind::Steady, 60, 600),
        ];
        let cut = |windows: &[TimeWindow]| left_out(windows, &phases);
        // Only what comes after the ramp-up, and nothing for one inside it.
        assert_eq!(cut(&[window(20, 75), window(5, 60)]), [window(60, 80)]);
        // Each bucket once, and no more than the run has.
        let several = [window(595, 900), window(112, 118), window(105, 121)];
        assert_eq!(cut(&several), [window(100, 130), window(590, 600)]);
    }
}
