//! The curves of a run's metrics, read from their files each time.

use std::sync::atomic::Ordering;

use redthread_analysis::Sentence;
use redthread_core::{
    CampaignId, FileId, FileKind, FileState, ReadOutcome, ReadSettings, ReadingState, RunId,
    TimeWindow, Timestamp,
};
use redthread_ingest::{Limits, metrics};
use redthread_storage::{FileRow, ObjectError};
use tokio::time::{Instant, timeout_at};
use tracing::{Instrument, Span, info_span};

use crate::drawings::Drawing;
use crate::evidence::{Remote, SetWhenDropped};
use crate::questions::QUERY_TIME;
use crate::reading::jtl_settings;
use crate::{AuthContext, QueryError, Result, Service, ServiceError};

/// How many values of a curve are kept. A chart has no room for more.
pub const MOST_POINTS: usize = 500;

/// One column of a file with metrics.
#[derive(Clone, Debug, PartialEq)]
pub struct MetricCurve {
    pub file: FileId,
    pub name: String,
    /// In order of time. Of each stretch, only the highest value.
    pub points: Vec<(Timestamp, f64)>,
    /// `None` when nothing was measured in this time.
    pub spread: Option<Spread>,
}

/// What a curve holds in a time, over every value and not only those that are kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    pub first: Timestamp,
    pub last: Timestamp,
    pub lowest: f64,
    pub average: f64,
    pub highest: f64,
}

impl Service {
    /// The curves of all files of a run that were read and count, or of only one, between
    /// two moments. Each has at
    /// most so many values, and never more than [`MOST_POINTS`].
    pub async fn metrics(
        &self,
        context: &AuthContext,
        run: RunId,
        only: Option<FileId>,
        window: TimeWindow,
        most: usize,
    ) -> Result<Vec<MetricCurve>> {
        self.require_run_role(context, run).await?;
        let files = self.store.files(run).await?;
        let mut curves = Vec::new();
        let is_wanted = |file: &FileRow| only.is_none_or(|only| only == file.id);
        let files = files.into_iter().filter(is_wanted);
        for file in files.filter(has_curves) {
            let id = file.id;
            let reading = self.read_curves(file, window, most);
            curves.extend(
                reading
                    .instrument(info_span!("read metrics", %run, file = %id))
                    .await?,
            );
        }
        Ok(curves)
    }

    /// Whether evidence can show this column of a file as a curve. The error says which ones it
    /// can, for whoever suggests it.
    pub async fn check_curve(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        file: FileId,
        columns: &[String],
    ) -> Result<()> {
        let file = self.require_file(context, file).await?;
        let its_run = self.store.run(file.run).await?;
        if its_run.is_none_or(|run| run.campaign != campaign) {
            return Err(ServiceError::NotFound);
        }
        curve_of(&file, columns).map(|_| ())
    }

    /// The one column that evidence names. `None` when its run has no such file any more, or when
    /// nothing was measured in this time. Whoever calls this has checked who is asking.
    pub(crate) async fn read_curve(
        &self,
        run: RunId,
        id: FileId,
        columns: &[String],
        window: Option<TimeWindow>,
    ) -> Result<Option<Drawing>> {
        let file = self.store.file(id).await?;
        let Some(file) = file.filter(|file| file.run == run) else {
            return Ok(None);
        };
        if file.kind == FileKind::Metrics && !has_curves(&file) {
            return Ok(None);
        }
        let name = curve_of(&file, columns)?.to_owned();
        let Some(window) = window.or_else(|| whole_time(&file)) else {
            return Ok(None);
        };
        let curves = self.read_curves(file, window, MOST_POINTS).await?;
        let found = curves.into_iter().find(|curve| curve.name == name);
        Ok(found
            .filter(|curve| !curve.points.is_empty())
            .map(|curve| Drawing::Curve {
                points: curve.points,
                limit: None,
                unit: String::new(),
            }))
    }

    /// Nothing when the file can't be read any more.
    pub(crate) async fn read_curves(
        &self,
        file: FileRow,
        window: TimeWindow,
        most: usize,
    ) -> Result<Vec<MetricCurve>> {
        let asked = Instant::now();
        let place = self.questions.take(asked).await?;
        let most = most.clamp(1, MOST_POINTS);
        let input = Remote::new(&self.files.objects, &file);
        let _end = SetWhenDropped::new(&input);
        let span = Span::current();
        let work = tokio::task::spawn_blocking(move || {
            let _place = place;
            span.in_scope(|| curves(input, &file.settings, file.id, window, most))
        });
        timeout_at(asked + QUERY_TIME, work)
            .await
            .map_err(|_| QueryError::TooSlow)?
            .map_err(|_| ServiceError::Internal("reading a file panicked"))?
    }
}

pub(crate) fn has_curves(file: &FileRow) -> bool {
    file.kind == FileKind::Metrics
        && file.state == FileState::Uploaded
        && file.reading == ReadingState::Read
        && !file.left_out
}

/// The one column that is named, when the file has it.
fn curve_of<'a>(file: &'a FileRow, columns: &[String]) -> Result<&'a str> {
    let refuse = |text: String| Err(ServiceError::NoDrawing(Sentence::new(text)));
    let Some(ReadOutcome::Metrics(report)) = &file.outcome else {
        return refuse(
            "Lines of a JTL can only be drawn as log or values. A curve needs a file of metrics \
             that was read, or a query."
                .to_owned(),
        );
    };
    let known = report.columns.join(", ");
    let [name] = columns else {
        return refuse(format!(
            "A curve shows one column. Name one of these: {known}."
        ));
    };
    match report.columns.iter().find(|column| *column == name) {
        Some(column) => Ok(column),
        None => refuse(format!("The file has no column {name}. It has {known}.")),
    }
}

/// From its first value to its last.
fn whole_time(file: &FileRow) -> Option<TimeWindow> {
    match &file.outcome {
        Some(ReadOutcome::Metrics(report)) => TimeWindow::new(report.first?, report.last?).ok(),
        _ => None,
    }
}

/// Off the async threads.
fn curves(
    input: Remote,
    settings: &ReadSettings,
    file: FileId,
    window: TimeWindow,
    most: usize,
) -> Result<Vec<MetricCurve>> {
    let broken = input.broken();
    let mut found: Vec<Highest> = Vec::new();
    let settings = jtl_settings(settings, Limits::METRICS);
    let read = metrics::read(input, &settings, |at, values| {
        let at = Timestamp::from_millis(at.as_millisecond());
        found.resize_with(found.len().max(values.len()), || {
            Highest::over(window, most)
        });
        for (highest, value) in found.iter_mut().zip(values) {
            if let Some(value) = value {
                highest.add(at, *value);
            }
        }
    });
    if broken.load(Ordering::Relaxed) {
        return Err(ObjectError::Unavailable.into());
    }
    let Ok(summary) = read else {
        return Ok(Vec::new());
    };
    let named = summary.columns.into_iter();
    Ok(named
        .map(|(place, name)| MetricCurve {
            file,
            name,
            points: found.get(place).map(Highest::points).unwrap_or_default(),
            spread: found.get(place).and_then(|highest| highest.spread.found()),
        })
        .collect())
}

/// Every value of a curve in a time, put together. `average` stands for the sum until the end.
#[derive(Default)]
struct Together {
    spread: Option<Spread>,
    count: u64,
}

impl Together {
    fn add(&mut self, at: Timestamp, value: f64) {
        self.count += 1;
        let spread = self.spread.get_or_insert(Spread {
            first: at,
            last: at,
            lowest: value,
            average: 0.0,
            highest: value,
        });
        spread.first = spread.first.min(at);
        spread.last = spread.last.max(at);
        spread.lowest = spread.lowest.min(value);
        spread.highest = spread.highest.max(value);
        spread.average += value;
    }

    fn found(&self) -> Option<Spread> {
        let spread = self.spread?;
        // Far fewer values than an f64 counts exactly.
        let average = spread.average / self.count as f64;
        Some(Spread { average, ..spread })
    }
}

/// The highest value of each stretch of a time.
struct Highest {
    window: TimeWindow,
    stretches: Vec<Option<(Timestamp, f64)>>,
    spread: Together,
}

impl Highest {
    fn over(window: TimeWindow, most: usize) -> Self {
        Self {
            window,
            stretches: vec![None; most],
            spread: Together::default(),
        }
    }

    fn add(&mut self, at: Timestamp, value: f64) {
        let (start, end) = (self.window.start(), self.window.end());
        if !(start..=end).contains(&at) {
            return;
        }
        self.spread.add(at, value);
        let since = |to: Timestamp| i128::from(to.as_millis()) - i128::from(start.as_millis());
        let stretch = since(at) * self.stretches.len() as i128 / (since(end) + 1);
        let stretch = usize::try_from(stretch).ok();
        let Some(highest) = stretch.and_then(|stretch| self.stretches.get_mut(stretch)) else {
            return;
        };
        if highest.is_none_or(|(_, most)| value > most) {
            *highest = Some((at, value));
        }
    }

    fn points(&self) -> Vec<(Timestamp, f64)> {
        self.stretches.iter().copied().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highest_value_of_each_stretch_stays() {
        let at = Timestamp::from_millis;
        let window = TimeWindow::new(at(1_000), at(1_000_999)).unwrap();
        let mut highest = Highest::over(window, MOST_POINTS);
        // Two thousand milliseconds for each of the 500 stretches.
        for millis in 0..1_000_000 {
            let value = if millis == 1_234 { 9.0 } else { 1.0 };
            highest.add(at(1_000 + millis), value);
        }
        highest.add(at(999), 99.0);
        highest.add(at(1_001_000), 99.0);
        let points = highest.points();
        assert_eq!(points.len(), MOST_POINTS);
        assert_eq!(points[0], (at(2_234), 9.0));
        assert_eq!(points[1], (at(3_000), 1.0));
        let spread = highest.spread.found().unwrap();
        assert_eq!((spread.first, spread.last), (at(1_000), at(1_000_999)));
        assert_eq!((spread.lowest, spread.highest), (1.0, 9.0));
        assert!((spread.average - 1.000_008).abs() < 1e-9);
    }

    #[test]
    fn few_values_all_stay() {
        let at = Timestamp::from_millis;
        let window = TimeWindow::new(at(0), at(1_200_000)).unwrap();
        let mut highest = Highest::over(window, MOST_POINTS);
        for step in 0..=120 {
            highest.add(at(step * 10_000), 1.0);
        }
        assert_eq!(highest.points().len(), 121);
    }
}
