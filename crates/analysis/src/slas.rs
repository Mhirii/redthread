//! The limits of a test, and whether a run keeps them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Duration;

use redthread_core::{
    Amount, ElementId, ElementKind, Figures, Limit, LimitCheck, Limits, Millis, Outcome,
    Percentile, Phase, Ratio, SampleOf, SlaVerdict, SlaVerdicts, Slas, TimeWindow,
};
use redthread_script::Script;
use serde::Deserialize;
use serde_saphyr::Spanned;

use crate::{Error, Method, Run};

/// Samples below which a limit isn't judged.
const FEWEST_SAMPLES: u64 = 20;

#[derive(Debug, thiserror::Error)]
pub enum SlaError {
    /// It isn't YAML, or has other parts than `default` and `overrides`.
    #[error("{message}")]
    Yaml { line: u64, message: String },
    #[error(
        "line {line}: `{name}` isn't a limit. Use avg_ms, p90_ms, any other percentile such as \
         p95_ms, or error_rate"
    )]
    UnknownMetric { line: u64, name: String },
    #[error("line {line}: `{name}` needs whole milliseconds, such as 1500")]
    NoTime { line: u64, name: String },
    #[error("line {line}: `error_rate` is a share from 0 to 1, such as 0.01 for 1%")]
    NoShare { line: u64 },
    #[error("there is no limit in it")]
    Empty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    default: Option<WrittenLimits>,
    overrides: Option<BTreeMap<String, WrittenLimits>>,
}

/// By name, and with the line each is on.
type WrittenLimits = BTreeMap<String, Spanned<Written>>;

#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Number(f64),
    /// Such as `1%` or `500ms`.
    Text(#[expect(dead_code, reason = "it is wrong, whatever it says")] String),
}

/// Reads the YAML of `docs/pipeline.md`.
pub fn read_slas(text: &str) -> Result<Slas, SlaError> {
    let file: File = serde_saphyr::from_str(text).map_err(|error| {
        let error = error.without_snippet();
        SlaError::Yaml {
            // Without a place, it is about the whole file.
            line: error.location().map_or(1, |place| place.line()),
            message: error.to_string(),
        }
    })?;
    let overrides = file.overrides.unwrap_or_default().into_iter();
    let overrides = overrides.map(|(name, written)| Ok((name, limits(&written)?)));
    let slas = Slas {
        default: limits(&file.default.unwrap_or_default())?,
        overrides: overrides.collect::<Result<_, SlaError>>()?,
    };
    if slas.is_empty() {
        return Err(SlaError::Empty);
    }
    Ok(slas)
}

fn limits(written: &WrittenLimits) -> Result<Limits, SlaError> {
    let mut limits = Limits::default();
    for (name, value) in written {
        let line = value.referenced.line();
        let value = match &value.value {
            Written::Number(value) => *value,
            // Neither a time nor a share.
            Written::Text(_) => f64::NAN,
        };
        if name == "error_rate" {
            limits.error_rate = Some(share(value).ok_or(SlaError::NoShare { line })?);
            continue;
        }
        let name = name.clone();
        let time = |name| millis(value).ok_or(SlaError::NoTime { line, name });
        if name == "avg_ms" {
            limits.average = Some(time(name)?);
        } else {
            let Some(percentile) = percentile(&name) else {
                return Err(SlaError::UnknownMetric { line, name });
            };
            limits.percentiles.insert(percentile, time(name)?);
        }
    }
    Ok(limits)
}

/// `p95_ms` is 95.
fn percentile(name: &str) -> Option<Percentile> {
    let percent = name.strip_prefix('p')?.strip_suffix("_ms")?;
    Percentile::new(percent.parse().ok()?).ok()
}

fn millis(value: f64) -> Option<Millis> {
    let is_whole = value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value);
    is_whole.then_some(Millis(value as u64))
}

fn share(value: f64) -> Option<Ratio> {
    let millionths = (value * 1_000_000.0).round();
    let is_share = (0.0..=1_000_000.0).contains(&millionths);
    Ratio::new(is_share.then_some(millionths as u32)?).ok()
}

impl Run {
    /// Compares the run and each of its phases with the limits, without the time that is left out.
    pub async fn verdicts(
        &self,
        script: &Script,
        slas: &Slas,
        method: &impl Method,
        phases: &[Phase],
        left_out: &[TimeWindow],
    ) -> Result<SlaVerdicts, Error> {
        let all = slas.overrides.values().chain([&slas.default]);
        let percentiles: BTreeSet<Percentile> = all
            .flat_map(|limits| limits.percentiles.keys().copied())
            .collect();
        let percentiles: Vec<Percentile> = percentiles.into_iter().collect();
        let figures = async |part: Option<TimeWindow>| -> Result<_, Error> {
            let figures = match part {
                Some(part) => method.figures(self, part, left_out, &percentiles).await?,
                None => Vec::new(),
            };
            let of_elements = figures.into_iter().filter_map(|one| match one.of {
                SampleOf::Element(element) => Some((element, one)),
                SampleOf::Label(_) => None,
            });
            Ok(of_elements.collect::<HashMap<ElementId, Figures>>())
        };
        let run = figures(self.span()).await?;
        let mut parts = Vec::new();
        for phase in phases {
            parts.push(figures(Some(phase.window)).await?);
        }

        let mut found = SlaVerdicts {
            verdicts: Vec::new(),
            without_samples: Vec::new(),
            unknown: unknown(script, slas),
        };
        for (element, limits) in covered(script, slas) {
            let Some(whole) = run.get(&element) else {
                found.without_samples.push(element);
                continue;
            };
            for limit in limits.list() {
                let phases = parts
                    .iter()
                    .map(|part| Some(check(limit, part.get(&element)?)));
                found.verdicts.push(SlaVerdict {
                    element,
                    limit,
                    run: check(limit, whole),
                    phases: phases.collect(),
                });
            }
        }
        Ok(found)
    }
}

fn check(limit: Limit, figures: &Figures) -> LimitCheck {
    let time = |millis| Amount::Time { millis };
    let (measured, is_over) = match limit {
        Limit::Average(limit) => {
            let average = figures.average();
            let millis = (average.as_micros() + 500) / 1_000;
            let millis = Millis(u64::try_from(millis).unwrap_or(u64::MAX));
            (time(millis), average > Duration::from_millis(limit.0))
        }
        Limit::Percentile(percentile, limit) => {
            let measured = figures.percentiles.get(&percentile);
            let measured = measured.copied().unwrap_or(Millis(0));
            (time(measured), measured > limit)
        }
        Limit::ErrorRate(limit) => {
            let ratio = figures.error_rate();
            (Amount::Share { ratio }, ratio > limit)
        }
    };
    let outcome = match is_over {
        _ if figures.samples < FEWEST_SAMPLES => Outcome::TooFew,
        true => Outcome::Broken,
        false => Outcome::Kept,
    };
    LimitCheck {
        samples: figures.samples,
        measured,
        outcome,
    }
}

/// Everything with limits, in the order of the script. The default is for the outermost user
/// actions, and for requests outside any. An override also reaches what is inside, but then only
/// its own limits count.
pub(crate) fn covered(script: &Script, slas: &Slas) -> Vec<(ElementId, Limits)> {
    let inside = inside_actions(script);
    let mut covered = Vec::new();
    for (at, one) in script.elements.iter().enumerate() {
        let is_inside = inside.contains(&one.id);
        if !one.enabled || !script.has_rows(at) {
            continue;
        }
        let own = slas.overrides.get(&one.name);
        let limits = match own {
            Some(own) if is_inside => own.clone(),
            Some(own) => own.or(&slas.default),
            None if is_inside => continue,
            None => slas.default.clone(),
        };
        covered.push((one.id, limits));
    }
    covered.retain(|(_, limits)| !limits.list().is_empty());
    covered
}

/// Everything that is in a user action.
pub(crate) fn inside_actions(script: &Script) -> HashSet<ElementId> {
    let mut inside = HashSet::new();
    let mut around = HashSet::new();
    // What is around an element comes before it.
    for one in &script.elements {
        let is_inside = one.parent.is_some_and(|parent| around.contains(&parent));
        if is_inside {
            inside.insert(one.id);
        }
        if is_inside || matches!(one.kind, ElementKind::Transaction { .. }) {
            around.insert(one.id);
        }
    }
    inside
}

fn unknown(script: &Script, slas: &Slas) -> Vec<String> {
    let names: HashSet<&str> = script
        .elements
        .iter()
        .enumerate()
        .filter(|(at, one)| one.enabled && script.has_rows(*at))
        .map(|(_, one)| one.name.as_str())
        .collect();
    let overrides = slas.overrides.keys();
    let unknown = overrides.filter(|name| !names.contains(name.as_str()));
    unknown.cloned().collect()
}
