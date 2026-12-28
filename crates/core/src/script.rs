//! What a JMX says will happen. It belongs to one JMX file, not to a run.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::ElementId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ElementKind {
    ThreadGroup,
    /// A user action.
    Transaction {
        /// "Generate parent sample": its row comes before those of its requests, not after.
        parent_sample: bool,
    },
    Controller,
    Sampler,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ScriptElement {
    pub id: ElementId,
    pub parent: Option<ElementId>,
    pub kind: ElementKind,
    /// As written, such as `Get product ${id}`.
    pub name: String,
    /// False when it or something around it is switched off, or it is a part that only runs
    /// where a module points to it.
    pub enabled: bool,
    pub is_user_action: bool,
}

/// A value of the script.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Setting<T> {
    /// What the script gives. A property on JMeter's command line can still replace a default
    /// written as `${__P(threads,10)}`. `None` when only the test itself knew.
    pub value: Option<T>,
    pub written: String,
}

/// The load one thread group makes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GroupLoad {
    pub element: ElementId,
    pub stage: Stage,
    pub on_error: OnError,
    /// `None` for the kinds that have a shape of their own, such as those of plugins.
    pub shape: Option<LoadShape>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Stage {
    SetUp,
    Main,
    TearDown,
}

/// What a thread does after a request fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum OnError {
    Continue,
    /// The rest of the iteration never runs.
    StartNextLoop,
    StopThread,
    StopTest,
    StopTestNow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LoadShape {
    pub threads: Setting<u32>,
    #[cfg_attr(test, ts(type = "Setting<{ secs: number; nanos: number }>"))]
    pub ramp_up: Setting<Duration>,
    pub loops: Setting<Loops>,
    /// Both only when the group has a schedule.
    #[cfg_attr(test, ts(type = "Setting<{ secs: number; nanos: number }> | null"))]
    pub delay: Option<Setting<Duration>>,
    #[cfg_attr(test, ts(type = "Setting<{ secs: number; nanos: number }> | null"))]
    pub duration: Option<Setting<Duration>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Loops {
    Forever,
    Times(u32),
}

/// A check the script makes on its responses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Assertion {
    pub name: String,
    /// It applies to this request, or to every request under this element. `None` is the whole
    /// test plan.
    pub on: Option<ElementId>,
    pub results: CheckedResults,
    pub check: Check,
}

/// Which results of a request a check reads. The nested ones are its redirects and embedded
/// resources, or the requests of a transaction with a parent sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum CheckedResults {
    Own,
    Nested,
    Both,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Check {
    Response {
        of: ResponsePart,
        how: Comparison,
        /// It passes when the texts are not there.
        negated: bool,
        /// One of the texts is enough.
        any: bool,
        texts: Vec<String>,
    },
    Duration {
        /// JMeter checks nothing when it is 0.
        #[cfg_attr(test, ts(type = "Setting<{ secs: number; nanos: number }>"))]
        at_most: Setting<Duration>,
    },
    Size {
        /// A variable holds the size itself.
        of: ResponsePart,
        bytes: Setting<u64>,
        order: Order,
    },
    /// It passes when the query finds something, or the expected value if there is one.
    Query {
        language: QueryLanguage,
        of: ResponsePart,
        query: String,
        expected: Option<Expected>,
        negated: bool,
    },
    /// Decided by a script.
    Script,
    /// Another kind, by its JMeter class.
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum QueryLanguage {
    JsonPath,
    JmesPath,
    XPath,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Expected {
    pub how: Comparison,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ResponsePart {
    /// Headers and body, as they came over the network.
    Whole,
    Body,
    Code,
    Message,
    Headers,
    Url,
    RequestHeaders,
    RequestBody,
    Variable(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Comparison {
    /// The text is somewhere in it.
    Substring,
    /// The regular expression is somewhere in it.
    Contains,
    /// The regular expression is all of it.
    Matches,
    Equals,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Order {
    Equal,
    NotEqual,
    More,
    Less,
    AtLeast,
    AtMost,
}
