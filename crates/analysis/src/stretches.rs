//! Where a number that is measured again and again is out of line with itself.

use std::ops::Range;

use crate::limits::{BEST, BEST_WINDOWS, FAR, IN_A_ROW, MAD_SCALE, OFF, OFF_SHARE};

/// What a number usually is, and how much it moves from one window to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Normal {
    pub middle: f64,
    pub spread: f64,
    /// The window in the middle of the part it comes from.
    pub at: usize,
}

impl Normal {
    /// Of the best part of a phase, where the numbers are lowest. `width` is that of a window.
    pub(crate) fn of(values: &[Option<f64>], width: usize) -> Option<Self> {
        let known = values.iter().enumerate();
        let known: Vec<(usize, f64)> = known
            .filter_map(|(at, value)| Some((at, (*value)?)))
            .collect();
        let part = (BEST / width)
            .max(BEST_WINDOWS)
            .min(known.len().div_ceil(2));
        if part == 0 {
            return None;
        }
        // The best part is also the calmest one, so it says too little about how much it moves.
        let changes = known.windows(2).map(|two| (two[1].1 - two[0].1).abs());
        let changes = MAD_SCALE * median(changes.collect()) / std::f64::consts::SQRT_2;
        let parts = known.windows(part).map(|part| {
            let middle = median(part.iter().map(|(_, value)| *value).collect());
            let away = part.iter().map(|(_, value)| (value - middle).abs());
            Self {
                middle,
                spread: changes.max(MAD_SCALE * median(away.collect())),
                at: part[part.len() / 2].0,
            }
        });
        parts.min_by(|one, other| {
            let middle = one.middle.total_cmp(&other.middle);
            middle.then(one.spread.total_cmp(&other.spread))
        })
    }

    /// Far more than what it usually moves.
    pub(crate) fn is_far(&self, value: f64) -> bool {
        value > self.middle + FAR * self.spread
    }

    pub(crate) fn is_off(&self, value: f64) -> bool {
        let share = OFF_SHARE * self.middle.abs();
        value > self.middle + OFF * self.spread && value > self.middle + share
    }
}

/// The middle one, or the lower of the two in the middle.
fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let middle = values.len().saturating_sub(1) / 2;
    values.get(middle).copied().unwrap_or_default()
}

/// Two windows in a row that are `beyond` begin one, and two others in a row end it. It goes back
/// over those that were already `off`. A window without a value or without a normal says nothing.
/// `length` is how many windows the value of one stands for.
pub(crate) fn stretches(
    values: &[Option<f64>],
    normals: &[Option<Normal>],
    length: impl Fn(usize) -> usize,
    beyond: impl Fn(usize, f64, Normal) -> bool,
    off: impl Fn(f64, Normal) -> bool,
) -> Vec<Range<usize>> {
    let known = values.iter().zip(normals).enumerate();
    let known: Vec<(usize, f64, Normal)> = known
        .filter_map(|(at, (value, normal))| Some((at, (*value)?, (*normal)?)))
        .collect();
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut open: Option<Range<usize>> = None;
    let (mut in_a_row, mut normal_ones) = (0, 0);
    for (position, &(at, value, normal)) in known.iter().enumerate() {
        if !beyond(at, value, normal) {
            (in_a_row, normal_ones) = (0, normal_ones + 1);
            if normal_ones == IN_A_ROW {
                found.extend(open.take());
            }
            continue;
        }
        (in_a_row, normal_ones) = (in_a_row + 1, 0);
        if let Some(open) = &mut open {
            open.end = at + length(at);
        } else if in_a_row == IN_A_ROW {
            let before = known[..=position + 1 - IN_A_ROW].iter().rev();
            let after = found.last().map_or(0, |last| last.end);
            let already = before.take_while(|(at, value, normal)| {
                *at >= after && (off(*value, *normal) || beyond(*at, *value, *normal))
            });
            let start = already.last().map_or(at, |(first, _, _)| *first);
            open = Some(start..at + length(at));
        }
    }
    found.extend(open);
    found
}
