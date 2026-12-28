//! Which request needs a value from which other one, and what the results say about it.

use serde::{Deserialize, Serialize};

use crate::{DependencyId, ElementId};

/// Below this many cases after a failure, chance alone could decide.
const FEWEST_CASES: u64 = 5;

/// How we know something about a script.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Provenance {
    /// The script says so.
    Static,
    /// Recognised in the code of a script, which may do something else in the end.
    Pattern,
    Ai {
        agent: String,
    },
    Human,
}

/// `to` reads a variable that `from` sets, itself or through a script. It belongs to one JMX file, not to a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Dependency {
    pub id: DependencyId,
    pub from: ElementId,
    pub to: ElementId,
    /// The one `to` reads.
    pub variable: String,
    pub provenance: Provenance,
}

impl Dependency {
    /// Shown as a guess until the results of the run or a person confirm it.
    pub fn is_guess(&self, check: JtlCheck) -> bool {
        match self.provenance {
            Provenance::Static | Provenance::Human => false,
            Provenance::Pattern | Provenance::Ai { .. } => check != JtlCheck::Consistent,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum JtlCheck {
    NotTested,
    Consistent,
    /// The model is wrong somewhere, or the request doesn't really need the value.
    Contradicted,
}

/// How often a request ran, and failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Outcomes {
    pub runs: u64,
    pub failed: u64,
}

impl Outcomes {
    pub fn count(&mut self, failed: bool) {
        self.runs += 1;
        self.failed += u64::from(failed);
    }
}

/// What one run says about a dependency: how its reader did after its source failed, and after
/// it succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DependencyCheck {
    pub dependency: DependencyId,
    pub after_failure: Outcomes,
    pub after_success: Outcomes,
}

impl DependencyCheck {
    pub fn new(dependency: DependencyId) -> Self {
        Self {
            dependency,
            after_failure: Outcomes::default(),
            after_success: Outcomes::default(),
        }
    }

    /// Adds the counts of another file of the same run.
    pub fn add(&mut self, other: &Self) {
        for (own, other) in [
            (&mut self.after_failure, other.after_failure),
            (&mut self.after_success, other.after_success),
        ] {
            own.runs += other.runs;
            own.failed += other.failed;
        }
    }

    /// Its reader has enough runs after a failure to tell, but fails nearly as often without one.
    pub fn fails_anyway(&self) -> bool {
        self.after_failure.runs >= FEWEST_CASES
            && self.after_success.runs > 0
            && self.result() == JtlCheck::NotTested
    }

    pub fn result(&self) -> JtlCheck {
        let (after, otherwise) = (self.after_failure, self.after_success);
        if after.runs < FEWEST_CASES || otherwise.runs == 0 {
            return JtlCheck::NotTested;
        }
        let wide = u128::from;
        if wide(after.failed) * 2 < wide(after.runs) {
            return JtlCheck::Contradicted;
        }
        // At least twice as often, compared without dividing.
        if wide(after.failed) * wide(otherwise.runs)
            >= 2 * wide(otherwise.failed) * wide(after.runs)
        {
            JtlCheck::Consistent
        } else {
            JtlCheck::NotTested
        }
    }
}

/// Times that `element` never ran because `because_of` failed and ended the iteration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Skipped {
    pub element: ElementId,
    pub because_of: ElementId,
    pub times: u64,
}

/// Something code could not work out, such as what a Groovy script sets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ScriptGap {
    /// The request with the script, or what the script hangs on.
    pub element: ElementId,
    /// Of the whole script, so an answer can be kept for every run that has it.
    pub content_hash: String,
    /// The script without its credentials, cut when it is very long. Empty when it is in a file
    /// of its own.
    pub excerpt: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(after_failure: (u64, u64), after_success: (u64, u64)) -> DependencyCheck {
        let outcomes = |(failed, runs)| Outcomes { runs, failed };
        DependencyCheck {
            dependency: DependencyId(1),
            after_failure: outcomes(after_failure),
            after_success: outcomes(after_success),
        }
    }

    #[test]
    fn what_the_counts_say() {
        use JtlCheck::{Consistent, Contradicted, NotTested};
        // Failed and all runs, after a failure and after a success.
        let cases = [
            ((0, 0), (0, 400), NotTested),
            ((4, 4), (0, 400), NotTested),
            ((5, 5), (0, 400), Consistent),
            ((5, 5), (0, 0), NotTested),
            ((0, 5), (0, 400), Contradicted),
            ((0, 5), (0, 0), NotTested),
            // Half is enough, less isn't.
            ((10, 20), (0, 400), Consistent),
            ((9, 20), (0, 400), Contradicted),
            // Twice as often is enough, less isn't.
            ((10, 20), (100, 400), Consistent),
            ((10, 20), (101, 400), NotTested),
            ((20, 20), (200, 400), Consistent),
            ((20, 20), (201, 400), NotTested),
            // The failure even helps.
            ((2, 20), (300, 400), Contradicted),
            ((u64::MAX, u64::MAX), (u64::MAX / 2, u64::MAX), Consistent),
        ];
        for (after_failure, after_success, expected) in cases {
            let check = check(after_failure, after_success);
            assert_eq!(check.result(), expected, "{check:?}");
        }
    }

    #[test]
    fn counts_of_two_files_add_up() {
        let mut whole = check((2, 3), (1, 10));
        whole.add(&check((3, 4), (0, 20)));
        assert_eq!(whole, check((5, 7), (1, 30)));
    }

    #[test]
    fn a_guess_until_the_results_agree() {
        let guess = |provenance, check| {
            let dependency = Dependency {
                id: DependencyId(1),
                from: ElementId(1),
                to: ElementId(2),
                variable: "token".to_owned(),
                provenance,
            };
            dependency.is_guess(check)
        };
        let ai = || Provenance::Ai {
            agent: "an agent".to_owned(),
        };
        for check in [JtlCheck::NotTested, JtlCheck::Contradicted] {
            assert!(guess(Provenance::Pattern, check));
            assert!(guess(ai(), check));
        }
        assert!(!guess(Provenance::Pattern, JtlCheck::Consistent));
        assert!(!guess(ai(), JtlCheck::Consistent));
        assert!(!guess(Provenance::Static, JtlCheck::Contradicted));
        assert!(!guess(Provenance::Human, JtlCheck::NotTested));
    }
}
