//! What the script of a run and its results say together. Worked out by a worker, kept as one file,
//! and sent as it is to the front end, which writes the sentences.

use serde::{Deserialize, Serialize};

use crate::{
    Assertion, Dependency, DependencyCheck, ElementId, FileId, GroupLoad, JtlCheck, ScriptElement,
    ScriptGap, Skipped,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ScriptResults {
    /// The main one.
    pub script: FileId,
    /// In the order of the script, each one after its parent.
    pub elements: Vec<ElementRows>,
    pub load: Vec<GroupLoad>,
    pub assertions: Vec<Assertion>,
    /// What each request reads and sets, in the order of the script.
    pub variables: Vec<ElementVariables>,
    pub dependencies: Vec<CheckedDependency>,
    /// Read, and nothing before it sets it.
    pub without_source: Vec<WithoutSource>,
    /// Reads that were not followed, because there were too many dependencies.
    pub unfollowed: u64,
    pub skipped: Vec<Skipped>,
    /// Those with the most rows first. Without their credentials.
    pub unmatched: Vec<UnmatchedLabel>,
    /// Unmatched rows whose label isn't listed.
    pub unlisted: u64,
    /// Labels that fit several elements, with the one each got. At most 1,000.
    pub guesses: Vec<GuessedLabel>,
    /// What people said about labels.
    pub chosen: Vec<ChosenLabel>,
    /// Requests that the results leave out. They may have run, so they aren't missing.
    pub hidden: Vec<ElementId>,
    /// Rows that couldn't be checked because they don't say which thread they are from.
    pub without_thread: u64,
    pub gaps: Vec<ScriptGap>,
    pub problems: Vec<ScriptProblem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ElementRows {
    pub element: ScriptElement,
    pub matched: u64,
    /// The most likely of several elements.
    pub guessed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ElementVariables {
    pub element: ElementId,
    pub reads: Vec<String>,
    pub sets: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct CheckedDependency {
    pub dependency: Dependency,
    pub counts: DependencyCheck,
    pub check: JtlCheck,
    /// Until the results or a person confirm it.
    pub guess: bool,
    /// What a person said about it: that it is real, or that it isn't.
    pub said: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GuessedLabel {
    pub label: String,
    pub element: ElementId,
    pub rows: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ChosenLabel {
    pub label: String,
    pub element: ElementId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct WithoutSource {
    pub element: ElementId,
    pub variable: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct UnmatchedLabel {
    pub label: String,
    pub reason: UnmatchedReason,
    pub rows: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum UnmatchedReason {
    /// No enabled thread group has the name in the thread's.
    UnknownGroup,
    /// Only an element of another thread group has this name.
    OtherGroup,
    /// Only an element that is switched off has this name.
    Disabled,
    /// A request has the name of a transaction, or the reverse.
    OtherKind,
    UnknownName,
    /// The script takes so long to compare with each label that matching was given up.
    TooMuchWork,
}

/// Part of the script that couldn't be followed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ScriptProblem {
    pub element: ElementId,
    pub kind: ScriptProblemKind,
    /// The file that an Include Controller names, without its folder.
    pub file: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ScriptProblemKind {
    /// An Include Controller names a file that isn't in the run.
    MissingFile,
    /// The included file has no test fragment, so JMeter runs nothing.
    NoFragment,
    /// A Module Controller points to something that isn't there, or that JMeter doesn't follow.
    MissingModule,
    /// It sets a variable whose name only the test knew.
    UnknownVariable,
}

/// Why a run has no script results, although it has a script.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ScriptRefusal {
    /// Several scripts, and none of them includes the others. A person has to say which one is the
    /// main one.
    ChooseMain {
        scripts: Vec<FileId>,
    },
    /// A module or include ends up running itself.
    RunsItself {
        script: FileId,
        line: u64,
    },
    TooDeep {
        script: FileId,
        line: u64,
        limit: u64,
    },
    TooLarge {
        script: FileId,
    },
}
