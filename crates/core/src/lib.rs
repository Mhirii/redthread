//! Domain types, ops, visibility, validation and red threads. No I/O.

mod access;

pub use access::{NotAnId, Role, SessionId, UnknownRole, UserId, WorkspaceId};
