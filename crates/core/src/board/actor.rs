use serde::{Deserialize, Serialize};

use crate::{Timestamp, UserId};

/// Who did something.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Actor {
    /// Signed in to the app.
    Person { user: UserId },
    Agent {
        name: String,
        /// As the agent says it with its call. Empty when it says nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        on_behalf_of: UserId,
    },
    Algorithm {
        name: String,
        version: String,
        started_by: Option<UserId>,
    },
}

impl Actor {
    /// An agent that works for this person.
    pub fn is_agent_of(&self, user: UserId) -> bool {
        matches!(self, Self::Agent { on_behalf_of, .. } if *on_behalf_of == user)
    }
}

/// A position in a campaign's log.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Seq(pub u64);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Stamp {
    pub by: Actor,
    pub at: Timestamp,
    pub seq: Seq,
}

/// A person checked it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Verification {
    pub by: UserId,
    pub at: Timestamp,
}
