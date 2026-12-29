//! Domain types, ops, visibility, validation and red threads. No I/O.

mod access;
mod analysis;
mod board;
mod campaign;
mod dependency;
mod file;
mod reading;
mod releases;
mod script;
mod script_results;
mod search;
mod theme;
mod time;
#[cfg(test)]
#[path = "../typescript.rs"]
mod typescript;

pub use access::{NotAnId, ProjectId, Role, SessionId, TokenId, UnknownRole, UserId, WorkspaceId};
pub use analysis::{
    AgainstBaseline, AnalysisResult, AsAWhole, Attributed, BadEdges, Began, Breaks, Broke,
    Capacity, Cascades, Cause, Clue, Compared, Course, Detected, Difference, Edges, FailureCode,
    Figures, GroupedBy, HeldLoad, HowItBroke, Incident, Judged, Limit, LimitCheck, Limits,
    MainAction, Measure, MeasuredPhase, MovedEdges, NamedElement, NotAPercentile, Note, NoteKind,
    Outage, Outcome, Percentile, Phase, PhaseKind, PhaseSource, Phases, PlannedUsers, Ramp,
    RunLoad, SampleKind, SampleOf, Scenario, ScenarioPoint, ScenarioRow, Seen, SharedBy, Sign,
    Signal, SlaVerdict, SlaVerdicts, Slas, TimePoint, TimeSplit, Timeout, Totals, WhyUnknown,
};
pub use board::*;
pub use campaign::{BadName, MAX_NAME_LENGTH, RunKind, UnknownRunKind, clean_name};
pub use dependency::{
    Dependency, DependencyCheck, JtlCheck, Outcomes, Provenance, ScriptGap, Skipped,
};
pub use file::{
    FileKind, FileState, MAX_PARTS, PART_SIZE, UnknownFileWord, part_count, part_length,
};
pub use reading::{
    DateOrder, JmxReport, JtlReport, Layout, LoadProblem, LoadProblemKind, LogMessage, LogReport,
    MetricsReport, MissingColumn, Packing, ReadOutcome, ReadSettings, ReadingState, Refusal,
    RowTime, TimeFormat,
};
pub use releases::{NearlyAllSlower, Release, ReleaseLine, ReleaseRun, Releases, SlowerByStep};
pub use script::{
    Assertion, Check, CheckedResults, Comparison, ElementKind, Expected, GroupLoad, LoadShape,
    Loops, OnError, Order, QueryLanguage, ResponsePart, ScriptElement, Setting, Stage,
};
pub use script_results::{
    CheckedDependency, ChosenLabel, ElementRows, ElementVariables, GuessedLabel, ScriptProblem,
    ScriptProblemKind, ScriptRefusal, ScriptResults, UnmatchedLabel, UnmatchedReason,
    WithoutSource,
};
pub use search::{Match, Piece, Search, Searched};
pub use theme::{Theme, UnknownTheme};
pub use time::{EndBeforeStart, Millis, TimeWindow, Timestamp};
