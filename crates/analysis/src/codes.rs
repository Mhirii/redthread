//! What failed requests ended with.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use datafusion::arrow::array::{Array, StringArray};
use redthread_core::{
    Amount, Attributed, Began, Cascades, Cause, ElementId, ElementKind, FailureCode, Incident,
    Limit, Measure, Outcome, SampleOf, SlaVerdict, SlaVerdicts,
};
use redthread_script::Script;

use crate::read::{integers, texts, times};
use crate::series::Grid;
use crate::{Error, Run};

/// A user action only repeats what failed in it, so none of this has those.
pub(crate) struct Codes {
    /// The bucket, the code and how many, without those that go back to another failure.
    own: HashMap<SampleOf, Vec<(usize, String, u64)>>,
    /// The most frequent message of each code of a request, and how often it is there.
    messages: HashMap<(SampleOf, String), (String, u64)>,
    actions: HashSet<ElementId>,
}

impl Run {
    pub(crate) async fn codes(
        &self,
        grid: &Grid,
        script: &Script,
        cascades: &Cascades,
    ) -> Result<Codes, Error> {
        let mut elsewhere: HashMap<(ElementId, usize, &str), u64> = HashMap::new();
        for one in &cascades.attributed {
            if let Some(bucket) = grid.bucket(one.at.as_millis()) {
                *elsewhere
                    .entry((one.element, bucket, &one.code))
                    .or_default() += one.failures;
            }
        }
        let mut own: HashMap<SampleOf, Vec<(usize, String, u64)>> = HashMap::new();
        for batch in self.context.sql(CODES).await?.collect().await? {
            let (at, failures) = (times(&batch, 0)?, integers(&batch, 4)?);
            let (elements, labels) = (texts(&batch, 1)?, texts(&batch, 2)?);
            let codes = texts(&batch, 3)?;
            for row in 0..batch.num_rows() {
                let Some(bucket) = grid.bucket(at.value(row)) else {
                    continue;
                };
                let of = sample_of(&elements, &labels, row)?;
                let code = codes.value(row);
                let there = match of {
                    SampleOf::Element(element) => elsewhere.get(&(element, bucket, code)),
                    SampleOf::Label(_) => None,
                };
                let there = there.copied().unwrap_or(0);
                let failures = failures.value(row).unsigned_abs().saturating_sub(there);
                if failures > 0 {
                    let all = own.entry(of).or_default();
                    all.push((bucket, code.to_owned(), failures));
                }
            }
        }
        let mut messages = HashMap::new();
        for batch in self.context.sql(MESSAGES).await?.collect().await? {
            let (elements, labels) = (texts(&batch, 0)?, texts(&batch, 1)?);
            let (codes, said) = (texts(&batch, 2)?, texts(&batch, 3)?);
            let failures = integers(&batch, 4)?;
            for row in 0..batch.num_rows() {
                let key = (
                    sample_of(&elements, &labels, row)?,
                    codes.value(row).to_owned(),
                );
                let message = said.value(row).to_owned();
                messages.insert(key, (message, failures.value(row).unsigned_abs()));
            }
        }
        let is_action = |kind| matches!(kind, ElementKind::Transaction { .. });
        let elements = script.elements.iter();
        let actions = elements.filter(|one| is_action(one.kind)).map(|one| one.id);
        Ok(Codes {
            own,
            messages,
            actions: actions.collect(),
        })
    }

    /// Failures that the load generator made itself, for want of ports or memory, of each request.
    pub(crate) async fn own_failures(&self) -> Result<HashMap<SampleOf, u64>, Error> {
        let mut own = HashMap::new();
        for batch in self.context.sql(OWN_FAILURES).await?.collect().await? {
            let (elements, labels) = (texts(&batch, 0)?, texts(&batch, 1)?);
            let failures = integers(&batch, 2)?;
            for row in 0..batch.num_rows() {
                let of = sample_of(&elements, &labels, row)?;
                own.insert(of, failures.value(row).unsigned_abs());
            }
        }
        Ok(own)
    }
}

/// What Java calls it when a machine has no ports or memory left, as in [`OWN_FAILURES`].
pub(crate) fn is_own(code: &str) -> bool {
    code.contains("BindException") || code.contains("OutOfMemoryError")
}

/// Whether the run breaks limits, and would keep all of them without these failures. A time that is
/// over its limit stays so, because a request that never left is no slow one. Several of them can be in
/// the same user action, so an action only counts as many as its request with the most.
pub(crate) fn passes_without(
    own: &HashMap<SampleOf, u64>,
    verdicts: &SlaVerdicts,
    script: &Script,
) -> bool {
    let keeps = |verdict: &SlaVerdict| {
        let (Limit::ErrorRate(limit), Amount::Share { ratio }) =
            (verdict.limit, verdict.run.measured)
        else {
            return false;
        };
        let of_it = own.iter().filter(|(of, _)| match of {
            SampleOf::Element(it) => {
                *it == verdict.element || script.is_inside(*it, verdict.element)
            }
            SampleOf::Label(_) => false,
        });
        let own = of_it.map(|(_, failures)| *failures).max().unwrap_or(0);
        let samples = u128::from(verdict.run.samples);
        let failures = (u128::from(ratio.millionths()) * samples + 500_000) / 1_000_000;
        let failures = failures.saturating_sub(own.into());
        let samples = samples.saturating_sub(own.into());
        failures * 1_000_000 <= u128::from(limit.millionths()) * samples
    };
    let broken = verdicts.verdicts.iter();
    let mut broken = broken
        .filter(|it| it.run.outcome == Outcome::Broken)
        .peekable();
    broken.peek().is_some() && broken.all(keeps)
}

fn sample_of(elements: &StringArray, labels: &StringArray, row: usize) -> Result<SampleOf, Error> {
    if elements.is_null(row) {
        return Ok(SampleOf::Label(labels.value(row).to_owned()));
    }
    let element = elements.value(row).parse();
    let element = element.map_err(|_| Error::NotOurs("rows"))?;
    Ok(SampleOf::Element(element))
}

impl Codes {
    /// When each request failed first, by buckets in order, and how often in each.
    pub(crate) fn failed(&self) -> impl Iterator<Item = (&SampleOf, BTreeMap<usize, u64>)> {
        self.own.iter().map(|(of, all)| {
            let mut buckets = BTreeMap::new();
            for (at, _, failures) in all {
                *buckets.entry(*at).or_default() += failures;
            }
            (of, buckets)
        })
    }

    /// Of one request at these times.
    pub(crate) fn within(&self, of: &SampleOf, buckets: &[Range<usize>]) -> Vec<FailureCode> {
        let mut found = Found::default();
        for (at, code, failures) in self.own.get(of).into_iter().flatten() {
            if buckets.iter().any(|one| one.contains(at)) {
                self.add(&mut found, of, code, *failures);
            }
        }
        list(found, false)
    }

    /// Of the requests that an incident is about, as far as they failed first.
    pub(crate) fn first(&self, incident: &Incident, buckets: &Range<usize>) -> Vec<FailureCode> {
        let mut found = Found::default();
        for signs in incident.signs.chunk_by(|one, next| one.of == next.of) {
            let is_about_errors = signs.iter().any(|one| {
                let is_limit = matches!(one.measure, Measure::Limit(Limit::ErrorRate(_)));
                one.measure == Measure::Errors || is_limit
            });
            let of = &signs[0].of;
            let all = self.own.get(of).filter(|_| is_about_errors);
            for (at, code, failures) in all.into_iter().flatten() {
                if buckets.contains(at) {
                    self.add(&mut found, of, code, *failures);
                }
            }
        }
        list(found, false)
    }

    pub(crate) fn later(&self, attributed: &[&Attributed]) -> Vec<FailureCode> {
        let mut found = Found::default();
        for one in attributed {
            if !self.actions.contains(&one.element) {
                let of = SampleOf::Element(one.element);
                self.add(&mut found, &of, &one.code, one.failures);
            }
        }
        list(found, true)
    }

    /// The request that more than half of these failures go back to, when it failed itself in this
    /// time.
    pub(crate) fn began(
        &self,
        attributed: &[&Attributed],
        buckets: &Range<usize>,
    ) -> Option<Began> {
        let (mut all, mut by_request) = (0, BTreeMap::new());
        for one in attributed {
            if one.is_own || is_own(&one.code) || self.actions.contains(&one.element) {
                continue;
            }
            all += one.failures;
            if let (Cause::Request(request), false) = (one.cause, one.is_guess) {
                *by_request.entry(request).or_insert(0) += one.failures;
            }
        }
        let (request, later) = by_request.into_iter().find(|(_, later)| later * 2 > all)?;
        let of = SampleOf::Element(request);
        let mut own = Found::default();
        for (at, code, failures) in self.own.get(&of)? {
            if buckets.contains(at) && !is_own(code) {
                self.add(&mut own, &of, code, *failures);
            }
        }
        let own = list(own, false);
        let failures = own.iter().map(|one| one.failures).sum();
        let first = own.into_iter().next()?;
        Some(Began {
            request,
            failures,
            code: first.code,
            message: first.message,
            later,
        })
    }

    fn add(&self, found: &mut Found, of: &SampleOf, code: &str, failures: u64) {
        let all = found.entry(code.to_owned()).or_default();
        all.0 += failures;
        let said = self.messages.get(&(of.clone(), code.to_owned()));
        if let Some((message, times)) = said.filter(|(_, times)| *times > all.1.1) {
            all.1 = (message.clone(), *times);
        }
    }
}

/// How many failures each code has, and its most frequent message with how often it is there.
type Found = BTreeMap<String, (u64, (String, u64))>;

fn list(found: Found, is_consequence: bool) -> Vec<FailureCode> {
    let codes = found.into_iter();
    let codes = codes.map(|(code, (failures, (message, _)))| FailureCode {
        code,
        message,
        failures,
        is_consequence,
    });
    let mut codes: Vec<FailureCode> = codes.collect();
    codes.sort_by_key(|one| std::cmp::Reverse(one.failures));
    codes
}

const CODES: &str = "
    SELECT timed.started_in, timed.element,
           CASE WHEN timed.element IS NULL THEN timed.label END AS label,
           coalesce(timed.code, '') AS code,
           count(*) AS failures
    FROM timed LEFT JOIN elements ON elements.element = timed.element
    WHERE NOT timed.success AND coalesce(elements.kind, timed.kind) <> 'transaction'
    GROUP BY 1, 2, 3, 4";

const MESSAGES: &str = "
    SELECT element, label, code, message, failures
    FROM (
        SELECT *, row_number() OVER (
                   PARTITION BY element, label, code ORDER BY failures DESC, message) AS place
        FROM (
            SELECT element, CASE WHEN element IS NULL THEN label END AS label,
                   coalesce(code, '') AS code, message, count(*) AS failures
            FROM rows
            WHERE message IS NOT NULL
            GROUP BY 1, 2, 3, 4
        )
    )
    WHERE place = 1";

/// What Java calls it when a machine has no ports or memory left.
const OWN_FAILURES: &str = "
    SELECT timed.element, CASE WHEN timed.element IS NULL THEN timed.label END AS label,
           count(*) AS failures
    FROM timed LEFT JOIN elements ON elements.element = timed.element
    WHERE NOT timed.success AND coalesce(elements.kind, timed.kind) <> 'transaction'
      AND (timed.code LIKE '%BindException%' OR timed.code LIKE '%OutOfMemoryError%')
    GROUP BY 1, 2";

#[cfg(test)]
mod tests {
    use redthread_core::Timestamp;

    use super::*;

    const LOGIN: ElementId = ElementId(1);
    const TOKEN: ElementId = ElementId(2);
    const PAGE: ElementId = ElementId(3);
    const PORTS: &str = "Non HTTP response code: java.net.BindException";

    /// Requests that failed after this one.
    fn after(request: ElementId, failures: u64) -> Attributed {
        let at = Timestamp::from_millis(0);
        Attributed {
            cause: Cause::Request(request),
            cause_at: at,
            element: PAGE,
            at,
            failures,
            is_guess: false,
            code: "401".to_owned(),
            is_own: false,
        }
    }

    fn began(attributed: &[Attributed]) -> Option<(ElementId, u64, String, u64)> {
        let failed = |code: &str, failures| (4, code.to_owned(), failures);
        let own = [
            (
                LOGIN,
                vec![
                    failed("503", 20),
                    failed("500", 7),
                    (99, "502".to_owned(), 90),
                ],
            ),
            (TOKEN, vec![failed(PORTS, 50), failed("500", 5)]),
        ];
        let own = own.map(|(request, all)| (SampleOf::Element(request), all));
        let codes = Codes {
            own: own.into(),
            messages: HashMap::new(),
            actions: HashSet::new(),
        };
        let attributed: Vec<&Attributed> = attributed.iter().collect();
        let found = codes.began(&attributed, &(0..10))?;
        Some((found.request, found.failures, found.code, found.later))
    }

    #[test]
    fn a_number_goes_to_the_request_behind_more_than_half() {
        let login = |later| Some((LOGIN, 27, "503".to_owned(), later));
        assert_eq!(began(&[after(LOGIN, 60), after(TOKEN, 40)]), login(60));
        assert_eq!(began(&[after(LOGIN, 50), after(TOKEN, 50)]), None);
        let guess = Attributed {
            is_guess: true,
            ..after(LOGIN, 20)
        };
        assert_eq!(
            began(&[after(LOGIN, 40), after(TOKEN, 40), guess.clone()]),
            None
        );
        // A guess is none of its number.
        assert_eq!(began(&[after(LOGIN, 60), guess]), login(60));
        assert_eq!(began(&[]), None);
        // It never failed itself.
        assert_eq!(began(&[after(PAGE, 60)]), None);
    }

    #[test]
    fn failures_of_the_load_generator_are_in_no_number() {
        let ports = Attributed {
            is_own: true,
            ..after(TOKEN, 500)
        };
        let later = Attributed {
            code: PORTS.to_owned(),
            ..after(LOGIN, 300)
        };
        let login = Some((LOGIN, 27, "503".to_owned(), 60));
        assert_eq!(began(&[after(LOGIN, 60), ports, later]), login);
        let token = Some((TOKEN, 5, "500".to_owned(), 60));
        assert_eq!(began(&[after(TOKEN, 60)]), token);
    }
}
