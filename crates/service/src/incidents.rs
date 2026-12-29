//! Putting the incidents of a run on the board of its campaign.

use redthread_core::{
    Action, Actor, Batch, BatchId, FileId, IncidentWords, LoadProblem, NodeKind, Op, ReadOutcome,
    ReadingState, RunId, Viewer, cards_for_incidents, cards_for_load_problems, change,
    hypotheses_for, visible_to,
};
use redthread_storage::FileRow;
use uuid::Uuid;

use crate::board::now;
use crate::{AuthContext, Result, Service, ServiceError};

/// Who the cards are by, as each of them says.
const ALGORITHM: &str = "detection";
const VERSION: &str = "1";

impl Service {
    /// Gives every incident of the newest result and every problem of the load generator a card,
    /// unless it has one or had one that a person removed, and suggests what may have caused it. Answers with how many cards are new. The same batch a second time adds
    /// nothing and counts those of the first that this person still sees.
    pub async fn put_incidents_on_board(
        &self,
        context: &AuthContext,
        run: RunId,
        batch: BatchId,
        words: &IncidentWords,
    ) -> Result<usize> {
        self.require_run_role(context, run).await?;
        let found = self.store.run(run).await?.ok_or(ServiceError::NotFound)?;
        let campaign = found.campaign;
        let findings = self.newest_findings(campaign, run).await?;
        let (findings, version) = findings.ok_or(ServiceError::NotAnalyzed)?;
        let logs = self.load_problems(run).await?;
        let user = context.user();
        let (mut open, done) = self.start(campaign, batch, user).await?;
        if done.is_some() {
            let records = open.records_from(batch).await?;
            let seen = visible_to(&open.board, Viewer::Team(user));
            let records = records.iter().take_while(|it| it.batch == batch);
            let added = records.filter(|it| match &it.op {
                Op::AddNode { id, content, .. } => {
                    seen.nodes().contains_key(id)
                        && matches!(content.kind, NodeKind::Symptom { .. })
                }
                // They are cards on the board too.
                Op::Propose { .. } => true,
                _ => false,
            });
            return Ok(added.count());
        }

        // What a later run shows about the others is still for Reconcile to say.
        if open.board_runs().await?.keys().all(|known| *known == run) {
            open.set_board_runs(&[(run, version)]).await?;
        }
        let known = open.incident_cards().await?;
        let mut of_run = known.iter().filter(|it| it.run == run);
        let known_load = open.load_cards(run).await?;
        let is_on = |card| open.board.nodes().contains_key(card);
        let is_gone =
            of_run.any(|it| !is_on(&it.card)) || known_load.iter().any(|it| !is_on(&it.card));
        let log = if is_gone {
            open.records().await?
        } else {
            Vec::new()
        };
        let new_id = || Uuid::new_v4().as_u128();
        let new = cards_for_incidents(&open.board, user, &findings, &known, &log, words, new_id);
        let load =
            cards_for_load_problems(&open.board, run, &logs, &known_load, &log, words, new_id);
        let ops: Vec<Op> = load.ops.into_iter().chain(new.ops).collect();
        let batch = Batch {
            id: batch,
            campaign,
            actor: Actor::Algorithm {
                name: ALGORITHM.to_owned(),
                version: VERSION.to_owned(),
                started_by: Some(user),
            },
            at: now(),
        };
        let mut board = open.board.clone();
        let mut records = Vec::new();
        if !ops.is_empty() {
            (board, records) = change(&board, &batch, Action::Do(ops))?;
        }
        // A card that came back counts with its new time.
        let is_new = |card| new.cards.iter().any(|it| it.card == card);
        let mut all = known.clone();
        all.retain(|it| !is_new(it.card));
        all.extend(new.cards.iter().cloned());
        let guesses = hypotheses_for(&board, user, &findings, &all, words, new_id);
        let is_suggestion = |it: &&Op| matches!(it, Op::Propose { .. });
        let suggestions = guesses.iter().filter(is_suggestion).count();
        if !guesses.is_empty() {
            let (with_them, suggested) = change(&board, &batch, Action::Do(guesses))?;
            board = with_them;
            records.extend(suggested);
        }
        if records.is_empty() {
            open.save_beside().await?;
            return Ok(0);
        }
        open.add_incident_cards(&new.cards).await?;
        open.add_load_cards(&load.cards).await?;
        open.save(&board, &records).await?;
        let (seq, cards) = (board.seq().0, new.cards.len() + load.cards.len());
        tracing::info!(%user, %campaign, %run, seq, cards, suggestions, "incidents were put on the board");
        Ok(cards + suggestions)
    }

    /// What the logs of a run say about the load generator.
    pub(crate) async fn load_problems(
        &self,
        run: RunId,
    ) -> Result<Vec<(FileId, Vec<LoadProblem>)>> {
        Ok(problems_in(self.store.files(run).await?))
    }
}

pub(crate) fn problems_in(files: Vec<FileRow>) -> Vec<(FileId, Vec<LoadProblem>)> {
    let logs = files.into_iter().filter_map(|file| match file.outcome {
        Some(ReadOutcome::Log(log)) if !file.left_out && file.reading == ReadingState::Read => {
            Some((file.id, log.problems))
        }
        _ => None,
    });
    logs.collect()
}
