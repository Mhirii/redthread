//! What a board is made of, the changes made to it, and how they are stored.
//!
//! The JSON of these types is kept for ever: names are never changed or reused.

mod actor;
mod amount;
mod conversation;
mod ids;
mod item;
mod limits;
mod link;
mod node;
mod op;
mod paragraph;
mod proposal;
mod record;

pub use actor::*;
pub use amount::*;
pub use conversation::*;
pub use ids::*;
pub use item::*;
pub use limits::*;
pub use link::*;
pub use node::*;
pub use op::*;
pub use paragraph::*;
pub use proposal::*;
pub use record::*;
