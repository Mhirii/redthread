//! Domain types, ops, visibility, validation and red threads. No I/O.

mod access;
mod board;
mod campaign;
mod time;
#[cfg(test)]
#[path = "../typescript.rs"]
mod typescript;

pub use access::{NotAnId, ProjectId, Role, SessionId, UnknownRole, UserId, WorkspaceId};
pub use board::*;
pub use campaign::{BadName, MAX_NAME_LENGTH, RunKind, UnknownRunKind, clean_name};
pub use time::{EndBeforeStart, Millis, TimeWindow, Timestamp};
