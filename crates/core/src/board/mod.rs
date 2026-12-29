//! What a board is made of, the changes made to it, and how they are stored.
//!
//! The JSON of these types is kept for ever: names are never changed or reused.

mod actor;
mod amount;
mod apply;
mod change;
mod conversation;
mod describe;
mod entered;
mod error;
mod format;
mod from_clues;
mod full;
mod history;
mod hypotheses;
mod ids;
mod incidents;
mod item;
mod limits;
mod link;
mod load_cards;
mod node;
mod op;
mod outside;
mod paragraph;
mod proposal;
mod reconcile;
mod record;
mod rules;
mod sight;
mod stale;
mod threads;
mod to_fetch;
mod undo;
mod visible;
mod who;

pub use actor::*;
pub use amount::*;
pub use apply::apply;
pub use change::{Action, Batch, change};
pub use conversation::*;
pub use describe::{MOST_CHARACTERS, MOST_LINES, describe};
pub use error::OpError;
pub use format::{ReadError, read_record, write_record};
pub use full::{Beside, Metric};
pub use history::{Happened, HistoryEntry, has_card, history};
pub use hypotheses::{ClueWords, FullWords, GuessWords, HypothesisWords, hypotheses_for};
pub use ids::*;
pub use incidents::{
    Findings, IncidentCard, IncidentWords, NewCards, RunFigures, Trouble, cards_for_incidents,
    name_in_title, without_number,
};
pub use item::*;
pub use limits::*;
pub use link::*;
pub use load_cards::{LoadCard, NewLoadCards, cards_for_load_problems};
pub use node::*;
pub use op::*;
pub use outside::Outside;
pub use paragraph::*;
pub use proposal::*;
pub use reconcile::{JudgedRun, Newness, ReconcileFact, Reconciled, Results, facts_for, reconcile};
pub use record::*;
pub use sight::Subject;
pub use stale::is_stale;
pub use threads::*;
pub use to_fetch::{Compare, KnownRun, ToFetch, Wanted, Why, to_fetch};
pub use undo::{UndoError, next_redo, next_undo, undo};
pub use visible::{Changes, Viewer, changes, visible_to};
