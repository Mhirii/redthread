//! What new results change on a board. What was measured goes straight in, and what follows from it
//! is only suggested. Nothing that a person entered changes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::incidents::{Elements, Script, Trouble, main_sign, over_the_run, shared, shown_measure};
use super::{
    Action, Actor, Amount, Batch, Beside, Board, Confidence, Field, Filled, Findings, IncidentCard,
    IncidentWords, Level, LinkContent, LinkId, LinkKind, Measured, NodeId, NodeKind, Op, OpError,
    OpRecord, Proposal, ProposalId, ProposalStatus, RunFigures, RunId, Seq, TimeSource, Viewer,
    cards_for_incidents, change, hypotheses_for, is_stale, visible_to,
};
use crate::{Incident, Measure, Phase, Signal, Skipped, TimeWindow, Timestamp, UserId};

/// The last results of a campaign.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    /// Every analyzed run, in their order.
    pub runs: Vec<RunFigures>,
    /// Those that were held against the limits, in the same order.
    pub judged: Vec<JudgedRun>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JudgedRun {
    pub run: RunId,
    pub newness: Newness,
    pub phases: Vec<Phase>,
    pub incidents: Vec<Incident>,
    /// Over the whole run.
    pub skipped: Vec<Skipped>,
    pub beside: Beside,
}

/// How the result of a run stands to the last Reconcile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Newness {
    /// It is the one that was there.
    Known,
    /// The run was analyzed again since.
    Again,
    /// The run had none.
    New,
}

/// What new results showed. It holds IDs and measured numbers, and no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ReconcileFact {
    /// A run with a new result.
    Run {
        run: RunId,
        /// It had an older one before.
        again: bool,
    },
    /// What this card is about is inside the limit in a newer run.
    Gone {
        card: NodeId,
        run: RunId,
        /// The number on the card.
        before: Amount,
        /// Over the whole newer run.
        after: Amount,
    },
    /// The same problem as in an earlier run.
    Again {
        card: NodeId,
        earlier: NodeId,
        at: Timestamp,
    },
    /// A problem that no earlier run had.
    New { card: NodeId, amount: Amount },
}

/// Without records and facts, there was nothing new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reconciled {
    pub board: Board,
    pub records: Vec<OpRecord>,
    /// The cards that are new or whose incident has another time now.
    pub cards: Vec<IncidentCard>,
    pub facts: Vec<ReconcileFact>,
}

/// Those that this person may know of.
pub fn facts_for(board: &Board, user: UserId, facts: &[ReconcileFact]) -> Vec<ReconcileFact> {
    let sees = |id| board.node_for(Some(user), id).is_ok();
    let known = facts.iter().copied().filter(|fact| match fact {
        ReconcileFact::Run { .. } => true,
        ReconcileFact::Gone { card, .. } | ReconcileFact::New { card, .. } => sees(*card),
        ReconcileFact::Again { card, earlier, .. } => sees(*card) && sees(*earlier),
    });
    known.collect()
}

/// Brings the board up to date for the person behind the batch, which is an algorithm's. Cards that
/// this person can't see are left out. `known` and `log` are those of [`cards_for_incidents`].
pub fn reconcile(
    board: &Board,
    batch: &Batch,
    results: Results,
    known: &[IncidentCard],
    log: &[OpRecord],
    words: &IncidentWords,
    new_id: impl FnMut() -> u128,
) -> Result<Reconciled, OpError> {
    let user = batch.actor.user().ok_or(OpError::NotAllowed)?;
    let mut work = Work {
        board: board.clone(),
        batch,
        user,
        records: Vec::new(),
        known: known.to_vec(),
        words,
        new_id,
    };
    let has_news = results.judged.iter().any(|it| it.newness != Newness::Known);
    let Results { mut runs, judged } = results;
    let mut looks = Vec::new();
    for one in judged {
        let findings = Findings {
            run: one.run,
            phases: one.phases,
            incidents: one.incidents,
            skipped: one.skipped,
            runs,
            beside: one.beside,
        };
        looks.push(work.measure(&findings, one.newness, log)?);
        runs = findings.runs;
    }
    // Also without news: someone else may have brought it, who doesn't see every card.
    work.suggest(&looks)?;
    let facts = if has_news || !work.records.is_empty() {
        work.facts(&looks, &runs)
    } else {
        Vec::new()
    };
    let changed = work.known.into_iter().filter(|it| !known.contains(it));
    Ok(Reconciled {
        cards: changed.collect(),
        board: work.board,
        records: work.records,
        facts,
    })
}

/// A run once its cards are up to date, as this person sees it.
struct Look {
    run: RunId,
    newness: Newness,
    cards: Vec<Held>,
    /// The cards whose incident is gone.
    gone: BTreeSet<NodeId>,
    /// All that went wrong, also as a consequence.
    trouble: BTreeSet<(Vec<String>, Trouble)>,
}

/// A card and the incident it is about.
struct Held {
    card: NodeId,
    path: Vec<String>,
    signal: Signal,
    measure: Measure,
    window: TimeWindow,
    /// By this batch.
    is_new: bool,
}

struct Work<'a, F> {
    board: Board,
    batch: &'a Batch,
    user: UserId,
    records: Vec<OpRecord>,
    known: Vec<IncidentCard>,
    words: &'a IncidentWords,
    new_id: F,
}

impl<F: FnMut() -> u128> Work<'_, F> {
    fn perform(&mut self, ops: Vec<Op>) -> Result<(), OpError> {
        if !ops.is_empty() {
            let (board, records) = change(&self.board, self.batch, Action::Do(ops))?;
            self.board = board;
            self.records.extend(records);
        }
        Ok(())
    }

    /// A symptom that this person sees.
    fn is_shown(&self, id: NodeId) -> bool {
        let node = self.board.node_for(Some(self.user), id);
        node.is_ok_and(|node| matches!(node.content.kind, NodeKind::Symptom { .. }))
    }

    /// Puts what was measured in one run on its cards, and gives new incidents theirs.
    fn measure(
        &mut self,
        findings: &Findings,
        newness: Newness,
        log: &[OpRecord],
    ) -> Result<Look, OpError> {
        let script = Script::of(findings);
        let found = findings.incidents.iter();
        let found = found.filter_map(|incident| {
            let main = main_sign(incident)?;
            let measure = shown_measure(incident, main);
            Some((script.card(incident, main), measure, incident))
        });
        let found: Vec<(IncidentCard, Measure, &Incident)> = found.collect();

        let about = self.assign(&found);
        let about = about.iter();
        let updates = about.filter_map(|(id, at)| self.update(*id, &script, found.get(*at)?.2));
        let updates = updates.collect();
        self.perform(updates)?;

        let new = cards_for_incidents(
            &self.board,
            self.user,
            findings,
            &self.known,
            log,
            self.words,
            &mut self.new_id,
        );
        self.perform(new.ops)?;
        let added: BTreeSet<NodeId> = new.cards.iter().map(|it| it.card).collect();
        self.known.retain(|it| !added.contains(&it.card));
        self.known.extend(new.cards);
        let guesses = hypotheses_for(
            &self.board,
            self.user,
            findings,
            &self.known,
            self.words,
            &mut self.new_id,
        );
        self.perform(guesses)?;

        let about = self.assign(&found);
        let cards = about.iter().filter_map(|(id, at)| {
            let (card, measure, _) = found.get(*at)?;
            Some(Held {
                card: *id,
                path: card.path.clone(),
                signal: card.signal,
                measure: *measure,
                window: card.window,
                is_new: added.contains(id),
            })
        });
        let cards = cards.collect();
        let of_run = self.known.iter().filter(|it| it.run == findings.run);
        let gone = of_run.filter(|known| {
            let is_it = |card: &IncidentCard| {
                card.is_like(known) && shared(card.window, known.window).is_some()
            };
            self.is_shown(known.card) && !found.iter().any(|(card, ..)| is_it(card))
        });
        Ok(Look {
            run: findings.run,
            newness,
            cards,
            gone: gone.map(|it| it.card).collect(),
            trouble: trouble(&script, &findings.incidents),
        })
    }

    /// Which incident each card is about that this person sees. A card follows its incident, so
    /// that the next result finds it at the time it has now.
    fn assign(&mut self, found: &[(IncidentCard, Measure, &Incident)]) -> BTreeMap<NodeId, usize> {
        let mut about = BTreeMap::new();
        // Each round settles at least one more incident on the card that has exactly its time.
        for _ in 0..=found.len() {
            let mut best: BTreeMap<NodeId, ((i64, bool), usize)> = BTreeMap::new();
            for (at, (incident, ..)) in found.iter().enumerate() {
                let Some(id) = incident.made_before(&self.board, &self.known, &[]) else {
                    continue;
                };
                let card = self.known.iter().find(|it| it.card == id);
                let Some(card) = card.filter(|_| self.is_shown(id)) else {
                    continue;
                };
                let Some(time) = shared(card.window, incident.window) else {
                    continue;
                };
                let fit = (time, card.window == incident.window);
                if best.get(&id).is_none_or(|(other, _)| fit > *other) {
                    best.insert(id, (fit, at));
                }
            }
            about = best.into_iter().map(|(id, (_, at))| (id, at)).collect();
            let mut has_moved = false;
            for card in &mut self.known {
                let incident = about.get(&card.card).and_then(|at| found.get(*at));
                if let Some((incident, ..)) = incident
                    && incident.window != card.window
                {
                    card.window = incident.window;
                    has_moved = true;
                }
            }
            if !has_moved {
                break;
            }
        }
        about
    }

    /// The new findings of a card, if they are others than it has. What the other runs measured
    /// doesn't count: it would take away the check of every older card.
    fn update(&self, id: NodeId, script: &Script<'_>, incident: &Incident) -> Option<Op> {
        let node = self.board.node_for(Some(self.user), id).ok()?;
        let NodeKind::Symptom {
            run,
            time: old_time,
            measured: old_measured,
            consequences: old_consequences,
            phases: old_phases,
            affected: old_affected,
            ..
        } = &node.content.kind
        else {
            return None;
        };
        let NodeKind::Symptom {
            mut time,
            mut measured,
            mut consequences,
            phases,
            affected,
            ..
        } = script.symptom(incident, main_sign(incident)?, self.words)
        else {
            return None;
        };
        let entered = &node.content.by_person;
        if entered.contains(&Field::Measured) {
            measured.clone_from(old_measured);
        }
        if entered.contains(&Field::Consequences) {
            consequences.clone_from(old_consequences);
        }
        if old_time.is_some_and(|it| it.source == TimeSource::Human) {
            time = *old_time;
        }
        let own = |measured: &Option<Measured>| {
            let mut measured = measured.clone();
            if let Some(it) = &mut measured {
                it.per_run.retain(|(one, _)| one == run);
            }
            measured
        };
        let is_same = own(&measured) == own(old_measured)
            && consequences == *old_consequences
            && time == *old_time
            && phases == *old_phases
            && affected == *old_affected;
        (!is_same).then_some(Op::SetFindings {
            id,
            measured,
            consequences,
            time,
            phases: Some(phases),
            affected: Some(affected),
        })
    }

    /// Suggests what the results prove, and takes back what they don't prove any more.
    fn suggest(&mut self, looks: &[Look]) -> Result<(), OpError> {
        let gone: BTreeSet<NodeId> = looks.iter().flat_map(|it| &it.gone).copied().collect();
        let seen = visible_to(&self.board, Viewer::Team(self.user));
        let joined = |a: NodeId, b: NodeId| {
            let mut links = seen.links.values();
            links.any(|link| {
                link.content.kind == LinkKind::Recurs && pair(link.from, link.to) == pair(a, b)
            })
        };
        let still_fits = |it: &Proposal, about: About| {
            !is_stale(&self.board, it)
                && match about {
                    // A run without a result says nothing about its cards.
                    About::Gone(id) => {
                        let mut held = looks.iter().flat_map(|look| &look.cards);
                        !held.any(|held| held.card == id)
                    }
                    About::Again(a, b) => !gone.contains(&a) && !gone.contains(&b) && !joined(a, b),
                }
        };

        let mut ops = Vec::new();
        // What is suggested already, or was decided.
        let mut settled = BTreeSet::new();
        for it in seen.proposals.values() {
            let Some(about) = About::of(it) else { continue };
            let is_settled = match it.status {
                ProposalStatus::Pending => {
                    let fits = still_fits(it, about);
                    if !fits && is_by(&it.actor, &self.batch.actor) {
                        ops.push(Op::WithdrawProposal { id: it.id });
                    }
                    fits
                }
                // The same problem stays the same. A card can change after someone kept it.
                ProposalStatus::Denied | ProposalStatus::Accepted => match about {
                    About::Again(..) => true,
                    About::Gone(_) => !is_stale(&self.board, it),
                },
                ProposalStatus::Withdrawn => false,
            };
            if is_settled {
                settled.insert(about);
            }
        }

        let mut wanted = Vec::new();
        for (at, look) in looks.iter().enumerate() {
            for held in &look.cards {
                if let Some(earlier) = earlier(looks, at, held)
                    && !joined(held.card, earlier)
                {
                    let id = LinkId((self.new_id)());
                    let op = recurs(id, held.card, earlier);
                    let about = About::again(held.card, earlier);
                    wanted.push((about, op, &self.words.came_back));
                }
            }
            for &id in &look.gone {
                let about = About::Gone(id);
                wanted.push((about, Op::RemoveNode { id }, &self.words.is_gone));
            }
        }
        for (about, op, reason) in wanted {
            if settled.insert(about) {
                let before = u64::try_from(ops.len()).unwrap_or_default();
                ops.push(Op::Propose {
                    id: ProposalId((self.new_id)()),
                    base_seq: Seq(self.board.seq.0 + before),
                    ops: vec![op],
                    reason: reason.clone(),
                    publish_case: None,
                    confidence: Some(Confidence::High),
                    rests_on: BTreeSet::new(),
                });
            }
        }
        self.perform(ops)
    }

    fn facts(&self, looks: &[Look], runs: &[RunFigures]) -> Vec<ReconcileFact> {
        let news = looks.iter().filter(|it| it.newness != Newness::Known);
        let mut facts: Vec<_> = news
            .map(|it| ReconcileFact::Run {
                run: it.run,
                again: it.newness == Newness::Again,
            })
            .collect();
        let mut came_back = Vec::new();
        let mut new = Vec::new();
        for (at, look) in looks.iter().enumerate() {
            for held in &look.cards {
                facts.extend(self.gone(looks, at, held, runs));
                if look.newness != Newness::New && !held.is_new {
                    continue;
                }
                if let Some(earlier) = earlier(looks, at, held) {
                    came_back.push(ReconcileFact::Again {
                        card: held.card,
                        earlier,
                        at: held.window.start(),
                    });
                } else if let Some(measured) = self.measured(held.card) {
                    new.push(ReconcileFact::New {
                        card: held.card,
                        amount: measured.value,
                    });
                }
            }
        }
        facts.extend(came_back);
        facts.extend(new);
        facts
    }

    fn measured(&self, card: NodeId) -> Option<&Measured> {
        match &self.board.nodes.get(&card)?.content.kind {
            NodeKind::Symptom { measured, .. } => measured.as_ref(),
            _ => None,
        }
    }

    /// Whether the newest result shows that a problem of an earlier run is over. It is said once,
    /// about the last card that had it.
    fn gone(
        &self,
        looks: &[Look],
        at: usize,
        held: &Held,
        runs: &[RunFigures],
    ) -> Option<ReconcileFact> {
        let later = looks.get(at + 1..)?;
        let newest = later.iter().rposition(|it| it.newness != Newness::Known)?;
        let (newest, between) = (later.get(newest)?, later.get(..newest)?);
        let about = (held.path.clone(), Trouble::of(held.measure));
        let mut others = between.iter();
        if others.any(|it| it.newness == Newness::Known || it.trouble.contains(&about))
            || newest.trouble.contains(&about)
        {
            return None;
        }
        let run = runs.iter().find(|it| it.run == newest.run)?;
        let elements = Elements::of(run);
        let mut figures = run.figures.iter();
        let same = figures.find(|it| elements.path(&it.of) == held.path)?;
        let after = over_the_run(same, held.measure)?;
        let measured = self.measured(held.card)?;
        // A person can have put another number on the card.
        measured.value.is_over(after)?;
        let is_over = measured.limit.and_then(|limit| after.is_over(limit));
        (is_over != Some(true)).then_some(ReconcileFact::Gone {
            card: held.card,
            run: newest.run,
            before: measured.value,
            after,
        })
    }
}

impl Amount {
    /// `None` when they measure different things.
    fn is_over(self, other: Self) -> Option<bool> {
        match (self, other) {
            (Self::Time { millis: a }, Self::Time { millis: b }) => Some(a > b),
            (Self::Share { ratio: a }, Self::Share { ratio: b }) => Some(a > b),
            (Self::PerSecond { thousandths: a }, Self::PerSecond { thousandths: b }) => Some(a > b),
            _ => None,
        }
    }
}

/// What a suggestion of this module is about.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum About {
    Again(NodeId, NodeId),
    Gone(NodeId),
}

impl About {
    fn again(a: NodeId, b: NodeId) -> Self {
        let (a, b) = pair(a, b);
        Self::Again(a, b)
    }

    fn of(proposal: &Proposal) -> Option<Self> {
        match proposal.ops.as_slice() {
            [Op::RemoveNode { id }] => Some(Self::Gone(*id)),
            [
                Op::AddLink {
                    from, to, content, ..
                },
            ] if content.kind == LinkKind::Recurs => Some(Self::again(*from, *to)),
            _ => None,
        }
    }
}

/// It has no direction.
fn pair(a: NodeId, b: NodeId) -> (NodeId, NodeId) {
    (a.min(b), a.max(b))
}

fn is_by(author: &Actor, algorithm: &Actor) -> bool {
    match (author, algorithm) {
        (Actor::Algorithm { name, .. }, Actor::Algorithm { name: other, .. }) => name == other,
        _ => false,
    }
}

/// The last card about the same request and signal in the nearest run before that has one.
fn earlier(looks: &[Look], at: usize, held: &Held) -> Option<NodeId> {
    let is_like = |it: &&Held| it.path == held.path && it.signal == held.signal;
    let before = looks.get(..at)?.iter().rev();
    let mut last = before.map(|look| {
        let like = look.cards.iter().filter(is_like);
        like.max_by_key(|it| (it.window.start(), it.card))
    });
    last.find_map(|it| it.map(|it| it.card))
}

fn recurs(id: LinkId, from: NodeId, to: NodeId) -> Op {
    Op::AddLink {
        id,
        from,
        to,
        level: Level::Internal,
        content: LinkContent {
            kind: LinkKind::Recurs,
            rationale: String::new(),
            rationale_by: Filled::Open,
            side_by: Filled::Open,
        },
    }
}

fn trouble(script: &Script<'_>, incidents: &[Incident]) -> BTreeSet<(Vec<String>, Trouble)> {
    let signs = incidents.iter().flat_map(|it| &it.signs);
    let signs = signs.map(|it| (script.path(&it.of), Trouble::of(it.measure)));
    let failed = incidents.iter().flat_map(|it| it.consequences.keys());
    let failed = failed.map(|id| {
        let path = script.path(&crate::SampleOf::Element(*id));
        (path, Trouble::Fails)
    });
    signs.chain(failed).collect()
}
