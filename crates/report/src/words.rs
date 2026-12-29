//! The sentences, as `web/src/text/en.json` has them.

use redthread_core::ReportVersion;
use serde::Deserialize;

/// Read from the whole file, of which it takes what a report needs.
#[derive(Clone, Debug, Deserialize)]
pub struct Words {
    pub(crate) report: ReportWords,
    pub(crate) results: RunResultWords,
    pub(crate) runs: RunWords,
}

impl Words {
    /// Of a report, without its ending. Ours can't be taken for the one of the client.
    pub fn file_name(&self, campaign: &str, version: ReportVersion) -> String {
        match version {
            ReportVersion::Internal => fill(&self.report.internal_file, &[("name", campaign)]),
            ReportVersion::Client => campaign.to_owned(),
        }
    }
}

/// What the page of a run says too.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RunResultWords {
    pub capacity: CapacityWords,
    pub says: NamesWords,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct NamesWords {
    pub two: String,
    pub more: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CapacityWords {
    pub users: Counted,
    pub load: String,
    pub up_to: String,
    pub highest: String,
    pub judged: String,
    pub broke: String,
    pub not_at: String,
    pub what: BrokeWords,
    pub lowest: String,
    pub again: String,
    pub no_limits: String,
    pub unknown: String,
    pub why: WhyWords,
    pub unchecked: Counted,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct BrokeWords {
    pub over_limit: Counted,
    pub until_the_end: Counted,
    pub drift: Counted,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct WhyWords {
    pub no_level: String,
    pub no_users: String,
    pub no_script: String,
    pub too_few_samples: String,
    pub load_generator: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RunWords {
    pub unnamed: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReportWords {
    pub version: String,
    pub internal_file: String,
    pub numbered: String,
    pub parts: PartWords,
    pub how: ScenarioWords,
    pub fixes: FixStatusWords,
    pub export: ExportWords,
    pub results: NoneWords,
    pub written: Written,
    pub slides: SlideWords,
}

/// What only slides say.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SlideWords {
    pub next: String,
    pub scenario: String,
    pub rows: String,
    pub users: String,
    pub average: String,
    pub chart: String,
    pub began: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PartWords {
    pub summary: String,
    pub how: String,
    pub results: String,
    pub findings: String,
    pub fixes: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ScenarioWords {
    pub scenario: String,
    pub share: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct FixStatusWords {
    pub done: String,
    pub worked: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct NoneWords {
    pub action: String,
    pub none: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ExportWords {
    pub columns: ColumnWords,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ColumnWords {
    pub failed: String,
    pub hits: String,
    pub times: String,
    pub average: String,
    pub p90: String,
    pub p95: String,
    pub p99: String,
}

/// A line for one, and one for any other number.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Counted {
    one: String,
    many: String,
}

impl Counted {
    pub fn of(&self, count: usize) -> &str {
        if count == 1 { &self.one } else { &self.many }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Written {
    pub about: String,
    pub stats: StatWords,
    pub summary: SummaryWords,
    pub runs: RunLineWords,
    pub how: HowWords,
    pub results: ResultWords,
    pub finding: FindingWords,
    pub fix: FixWords,
    pub metrics: MetricWords,
    pub limits: LimitWords,
    pub amounts: AmountWords,
    pub list: ListWords,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StatWords {
    pub part: String,
    pub over: String,
    pub over_in_some: String,
    pub furthest: String,
    pub failed: String,
    pub users: String,
    pub tests: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SummaryWords {
    pub ran_on: Counted,
    pub ran_between: Counted,
    pub kept: Counted,
    pub broke: Counted,
    pub broke_in_some: Counted,
    pub furthest: String,
    pub causes: Counted,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunLineWords {
    pub went: String,
    pub both: String,
    pub kept: Counted,
    pub broke: Counted,
    pub kept_requests: Counted,
    pub broke_requests: Counted,
    pub failed: String,
    pub failed_both: String,
    pub verdict: VerdictWords,
    pub means: MeansWords,
    pub changed: String,
    pub failed_requests: Direction,
    pub actions_over: Direction,
    pub requests_over: Direction,
    pub users: Direction,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VerdictWords {
    pub load_generator: String,
    pub no_limits: String,
    pub too_few_samples: String,
    pub unchecked: String,
    pub not_met: String,
    pub not_met_overall: String,
    pub not_at_every_load: String,
    pub met_overall: String,
    pub met_as_far: String,
    pub met: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MeansWords {
    pub handled: String,
    pub not_handled: String,
    pub baseline: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Direction {
    pub fell: String,
    pub rose: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HowWords {
    pub ran: String,
    pub ran_alone: String,
    pub ran_unknown: String,
    pub limits_of_all: String,
    pub limits_of_one: String,
    pub method: String,
    pub zone: String,
    pub actions: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResultWords {
    pub when: String,
    pub whole_test: String,
    pub reached: String,
    pub fell: String,
    pub allowed: String,
    pub began: Counted,
    pub began_here: Counted,
    pub most_often: String,
    pub later: Counted,
    pub slower_with_users: String,
    pub slower_unknown: String,
    pub slower: String,
    pub faster: String,
    pub too_few: String,
    pub left_out: String,
    pub never_arrived: Counted,
    pub all_actions: String,
    pub all_requests: String,
    pub within: String,
    pub one_of_its: String,
    pub over: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct FindingWords {
    pub measured: String,
    pub limit: String,
    pub usual: String,
    pub scenarios: String,
    pub others: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct FixWords {
    pub open: String,
    pub status: String,
    pub effort: String,
    pub fixes: String,
    pub what: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct MetricWords {
    pub average: String,
    pub percentile: String,
    pub errors: String,
    pub throughput: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct LimitWords {
    pub average: String,
    pub percentile: String,
    pub errors: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct AmountWords {
    pub millis: String,
    pub seconds: String,
    pub percent: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ListWords {
    pub next: String,
    pub last: String,
    pub more: String,
}

/// Puts the values in place of the words in braces, in one go: a value can have braces too.
pub(crate) fn fill(line: &str, values: &[(&str, &str)]) -> String {
    let mut text = String::new();
    let mut rest = line;
    while let Some(start) = rest.find('{') {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        let value = values.iter().find_map(|(name, value)| {
            let after = rest.strip_prefix('{')?.strip_prefix(name)?;
            Some((*value, after.strip_prefix('}')?))
        });
        match value {
            Some((value, after)) => {
                text.push_str(value);
                rest = after;
            }
            None => {
                text.push('{');
                rest = &rest[1..];
            }
        }
    }
    text + rest
}

impl ListWords {
    /// "A, B and C", with no more than `most` names.
    pub fn of(&self, names: &[String], most: usize) -> String {
        if names.len() > most {
            let shown = names[..most].join(&self.next);
            let more = (names.len() - most).to_string();
            return fill(&self.more, &[("names", &shown), ("count", &more)]);
        }
        match names {
            [] => String::new(),
            [one] => one.clone(),
            [first @ .., last] => {
                let first = first.join(&self.next);
                fill(&self.last, &[("names", &first), ("last", last)])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn a_value_with_braces_stays_as_it_is() {
        let values = [("a", "{b}"), ("b", "x")];
        assert_eq!(fill("{a} {b} {c} {", &values), "{b} x {c} {");
    }
}
