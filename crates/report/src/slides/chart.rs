//! Users and response time of a run, as a chart that PowerPoint draws itself.

use std::fmt::Write as _;

use jiff::Timestamp as Instant;
use jiff::tz::TimeZone;
use redthread_core::{ScenarioPoint, TimeWindow, Timestamp};

use super::xml::{HEAD, Ink, Look, escaped};
use crate::words::SlideWords;

/// More say nothing on a slide.
const MOST: usize = 300;
const DAY: f64 = 86_400.0;
/// Between two times under the chart, in seconds.
const STEPS: [u32; 12] = [
    60, 120, 300, 600, 900, 1_800, 3_600, 7_200, 10_800, 21_600, 43_200, 86_400,
];
const TICKS: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Moment {
    /// In days since the midnight before the run, as PowerPoint counts time.
    pub at: f64,
    /// It has no values then, and the lines have a gap.
    pub is_left_out: bool,
    pub users: Option<u64>,
    /// In seconds. `None` when nothing started then, and the line goes on to the next one.
    pub average: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Chart {
    pub moments: Vec<Moment>,
}

/// The highest number of users and the average over all samples, of every few points.
/// `time` gives the place of a point on the axis.
fn thinned(
    points: &[ScenarioPoint],
    left_out: &[TimeWindow],
    time: impl Fn(Timestamp) -> f64,
) -> Vec<Moment> {
    let size = points.len().div_ceil(MOST).max(1);
    let is_left_out = |at: Timestamp| {
        let mut all = left_out.iter();
        all.any(|it| it.start() <= at && at < it.end())
    };
    let groups = points.chunks(size).map(|group| {
        let kept = group.iter().filter(|it| !is_left_out(it.at));
        let users = kept.clone().filter_map(|it| it.users).max();
        let (mut samples, mut sum) = (0, 0.0);
        for (count, average) in kept.filter_map(|it| Some((it.samples, it.average?))) {
            samples += count;
            sum += seconds(average.0) * float(count);
        }
        let average = (samples > 0).then(|| sum / float(samples));
        Moment {
            at: time(group[0].at),
            is_left_out: group.iter().all(|it| is_left_out(it.at)),
            users,
            average,
        }
    });
    groups.collect()
}

#[expect(clippy::cast_precision_loss, reason = "a chart shows far fewer digits")]
fn float(number: u64) -> f64 {
    number as f64
}

fn seconds(millis: u64) -> f64 {
    float(millis) / 1_000.0
}

impl Chart {
    /// `None` when there is nothing to draw.
    pub fn new(points: &[ScenarioPoint], left_out: &[TimeWindow], zone: &TimeZone) -> Option<Self> {
        let first = points.first()?.at;
        let local = Instant::from_millisecond(first.as_millis()).ok()?;
        let local = local.to_zoned_datetime(zone.clone());
        let clock = local.time();
        let start = f64::from(clock.hour()) * 3_600.0
            + f64::from(clock.minute()) * 60.0
            + f64::from(clock.second());
        let moments = thinned(points, left_out, |at| {
            let since = u64::try_from(at.as_millis() - first.as_millis()).unwrap_or_default();
            (start + seconds(since)) / DAY
        });
        let has_lines = moments.iter().any(|it| it.average.is_some());
        (moments.len() > 1 && has_lines).then_some(Self { moments })
    }

    pub fn xml(&self, words: &SlideWords) -> String {
        let has_users = self.moments.iter().any(|it| it.users.is_some());
        let users = self.line(0, &words.users, Ink::Muted, |it| {
            it.users.map(|it| it.to_string())
        });
        let average = self.line(1, &words.average, Ink::Lead, |it| {
            it.average.map(|it| format!("{it:.3}"))
        });
        let mut lines = String::new();
        if has_users {
            lines += &users;
        }
        // Without users, the only axis is the one of the times.
        let second = if has_users { [3, 4] } else { [1, 2] };
        if has_users {
            lines = plot(&lines, [1, 2]) + &plot(&average, second);
            lines += &self.times(1, 2, false);
            lines += &values(2, 1, &words.users, true, false);
            lines += &self.times(3, 4, true);
            lines += &values(4, 3, &words.average, false, true);
        } else {
            lines = plot(&average, second);
            lines += &self.times(1, 2, false);
            lines += &values(2, 1, &words.average, true, false);
        }
        format!(
            "{HEAD}<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" \
             xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
             xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
             <c:date1904 val=\"0\"/><c:roundedCorners val=\"0\"/><c:chart><c:autoTitleDeleted \
             val=\"1\"/><c:plotArea><c:layout/>{lines}<c:spPr><a:noFill/></c:spPr></c:plotArea>\
             <c:legend><c:legendPos val=\"t\"/><c:overlay val=\"0\"/>{}</c:legend>\
             <c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart>\
             <c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>{}</c:chartSpace>",
            letters(12),
            letters(11)
        )
    }

    fn line(
        &self,
        at: u8,
        name: &str,
        ink: Ink,
        value: impl Fn(&Moment) -> Option<String>,
    ) -> String {
        // Without a value between two others, the line would have a gap there too.
        let moments = self.moments.iter();
        let moments = moments.filter(|it| it.is_left_out || value(it).is_some());
        let moments: Vec<&Moment> = moments.collect();
        let count = moments.len();
        let list = |tag: &str, value: &dyn Fn(&Moment) -> Option<String>| {
            let mut out = format!(
                "<c:{tag}><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"{count}\"/>"
            );
            for (at, moment) in moments.iter().enumerate() {
                if let Some(value) = value(moment) {
                    let _ = write!(out, "<c:pt idx=\"{at}\"><c:v>{value}</c:v></c:pt>");
                }
            }
            out + &format!("</c:numLit></c:{tag}>")
        };
        format!(
            "<c:ser><c:idx val=\"{at}\"/><c:order val=\"{at}\"/><c:tx><c:v>{}</c:v></c:tx><c:spPr>\
             <a:ln w=\"25400\" cap=\"rnd\">{}<a:round/></a:ln></c:spPr><c:marker><c:symbol \
             val=\"none\"/></c:marker>{}{}<c:smooth val=\"0\"/></c:ser>",
            escaped(name),
            ink.fill(),
            list("xVal", &|it| Some(format!("{:.8}", it.at))),
            list("yVal", &value),
        )
    }

    /// The axis of the times. The one of the second line is the same and doesn't show.
    fn times(&self, own: u8, other: u8, is_hidden: bool) -> String {
        let ends = (self.moments.first(), self.moments.last());
        let (first, last) = ends
            .0
            .zip(ends.1)
            .map_or((0.0, 1.0), |it| (it.0.at, it.1.at));
        let mut steps = STEPS.iter().map(|it| f64::from(*it) / DAY);
        let step = steps.find(|it| (last - first) / it <= TICKS).unwrap_or(1.0);
        // A bit more, or rounding could show 10:59 for 11:00.
        let edge = |at: f64| at * step + 1e-7;
        format!(
            "<c:valAx><c:axId val=\"{own}\"/><c:scaling><c:orientation val=\"minMax\"/>\
             <c:max val=\"{:.8}\"/><c:min val=\"{:.8}\"/></c:scaling><c:delete val=\"{}\"/>\
             <c:axPos val=\"b\"/><c:numFmt formatCode=\"hh:mm\" sourceLinked=\"0\"/>\
             <c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos \
             val=\"nextTo\"/><c:spPr><a:ln w=\"9525\">{}</a:ln></c:spPr><c:crossAx \
             val=\"{other}\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"midCat\"/>\
             <c:majorUnit val=\"{step:.10}\"/></c:valAx>",
            edge((last / step).ceil()),
            edge((first / step).floor()),
            u8::from(is_hidden),
            Ink::Muted.fill(),
        )
    }
}

fn plot(lines: &str, axes: [u8; 2]) -> String {
    format!(
        "<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>{lines}\
         <c:axId val=\"{}\"/><c:axId val=\"{}\"/></c:scatterChart>",
        axes[0], axes[1]
    )
}

fn values(own: u8, other: u8, name: &str, has_grid: bool, is_right: bool) -> String {
    let grid = if has_grid {
        "<c:majorGridlines><c:spPr><a:ln w=\"6350\"><a:solidFill><a:schemeClr val=\"accent6\"/>\
         </a:solidFill></a:ln></c:spPr></c:majorGridlines>"
    } else {
        ""
    };
    let (side, crosses) = if is_right { ("r", "max") } else { ("l", "min") };
    let title = Look {
        size: 11,
        is_bold: false,
        ink: Ink::Muted,
    };
    format!(
        "<c:valAx><c:axId val=\"{own}\"/><c:scaling><c:orientation val=\"minMax\"/><c:min \
         val=\"0\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{side}\"/>{grid}<c:title><c:tx>\
         <c:rich><a:bodyPr rot=\"-5400000\" vert=\"horz\"/><a:lstStyle/><a:p>{}</a:p></c:rich>\
         </c:tx><c:overlay val=\"0\"/></c:title><c:numFmt formatCode=\"General\" \
         sourceLinked=\"0\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/>\
         <c:tickLblPos val=\"nextTo\"/><c:spPr><a:ln><a:noFill/></a:ln></c:spPr><c:crossAx \
         val=\"{other}\"/><c:crosses val=\"{crosses}\"/><c:crossBetween val=\"midCat\"/></c:valAx>",
        title.run(name)
    )
}

fn letters(size: u32) -> String {
    format!(
        "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"{}\">{}</a:defRPr></a:pPr>\
         <a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>",
        size * 100,
        Ink::Muted.fill()
    )
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use redthread_core::{Millis, ScenarioPoint, TimeWindow, Timestamp};

    use super::{Chart, DAY, MOST};

    /// 3 March 2026, 09:00 UTC.
    const START: i64 = 1_772_528_400_000;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_millis(START + second * 1_000)
    }

    fn points(count: i64) -> Vec<ScenarioPoint> {
        let point = |it| ScenarioPoint {
            at: at(it * 10),
            users: Some(if it == 1_234 { 777 } else { 100 }),
            average: Some(Millis(if it % 2 == 0 { 1_000 } else { 4_000 })),
            samples: if it % 2 == 0 { 20 } else { 10 },
            failures: 0,
        };
        (0..count).map(point).collect()
    }

    #[test]
    fn a_long_run_keeps_its_highest_users_and_its_average() {
        let zone = TimeZone::get("Europe/Zurich").unwrap();
        let chart = Chart::new(&points(8 * 360), &[], &zone).unwrap();
        assert!(chart.moments.len() <= MOST);
        assert_eq!(
            chart.moments.iter().filter_map(|it| it.users).max(),
            Some(777)
        );
        // 10:00 in Zurich.
        let first = chart.moments[0];
        assert!((first.at * DAY - 36_000.0).abs() < 1e-6);
        assert!((first.average.unwrap() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn few_samples_still_make_one_line() {
        let mut points = points(60);
        for (number, point) in points.iter_mut().enumerate() {
            if number % 3 > 0 {
                (point.average, point.samples) = (None, 0);
            }
        }
        let left_out = [TimeWindow::new(at(300), at(330)).unwrap()];
        let chart = Chart::new(&points, &left_out, &TimeZone::UTC).unwrap();
        let line = chart.line(0, "", super::Ink::Lead, |it| {
            it.average.map(|it| it.to_string())
        });
        let (_, line) = line.split_once("<c:yVal>").unwrap();
        // 20 with a sample, of which one is left out, and two more that are.
        assert!(line.contains("<c:ptCount val=\"22\"/>"));
        assert_eq!(line.matches("<c:pt ").count(), 19);
        assert!(line.contains("idx=\"9\"") && !line.contains("idx=\"10\""));
    }

    #[test]
    fn time_that_is_left_out_is_a_gap() {
        let left_out = [TimeWindow::new(at(100), at(200)).unwrap()];
        let chart = Chart::new(&points(60), &left_out, &TimeZone::UTC).unwrap();
        for (number, moment) in chart.moments.iter().enumerate() {
            let is_gap = (10..20).contains(&number);
            assert_eq!(moment.users.is_none(), is_gap, "{number}");
            assert_eq!(moment.average.is_none(), is_gap, "{number}");
        }
        assert_eq!(Chart::new(&[], &[], &TimeZone::UTC), None);
    }
}
