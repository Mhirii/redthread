//! Finds the cards and files of a project by what is in them.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use redthread_core::{
    CampaignId, EvidenceContent, FileId, FileKind, Node, NodeId, NodeKind, Piece, ProjectId,
    ReadOutcome, Role, RunId, Search, Searched, Source, Viewer, visible_to,
};
use redthread_storage::FileWords;

use crate::{AuthContext, Result, Service};

/// How many cards and how many files someone gets.
const MOST: usize = 30;

#[derive(Debug, Default)]
pub struct Found {
    pub cards: Vec<FoundCard>,
    /// Empty for a viewer, who may not know that there are files.
    pub files: Vec<FoundFile>,
    /// There are more of either.
    pub more: bool,
}

#[derive(Debug)]
pub struct FoundCard {
    pub id: NodeId,
    pub title: String,
    pub kind: &'static str,
    pub campaign: CampaignId,
    pub campaign_name: String,
    /// Where the words are, unless they are only in names.
    pub line: Vec<Piece>,
}

#[derive(Debug)]
pub struct FoundFile {
    pub id: FileId,
    pub name: String,
    pub kind: FileKind,
    pub run: RunId,
    pub run_number: i32,
    pub run_name: Option<String>,
    pub campaign_name: String,
    /// Where the words are, unless they are only in names.
    pub line: Vec<Piece>,
}

struct Place {
    campaign: String,
    number: i32,
    run: Option<String>,
}

fn kind_of(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Symptom { .. } => "symptom",
        NodeKind::Evidence { .. } => "evidence",
        NodeKind::Hypothesis { .. } => "hypothesis",
        NodeKind::RootCause { .. } => "root_cause",
        NodeKind::Recommendation { .. } => "recommendation",
        NodeKind::Change { .. } => "change",
        NodeKind::OpenQuestion { .. } => "open_question",
        NodeKind::Note => "note",
    }
}

/// What a card says, next to its title.
fn texts_of(node: &Node, files: &BTreeMap<FileId, String>) -> Vec<String> {
    let mut texts = vec![node.content.body.clone()];
    match &node.content.kind {
        NodeKind::Symptom {
            affected,
            consequences,
            codes,
            ..
        } => {
            texts.extend(affected.iter().cloned());
            texts.extend(consequences.iter().map(|failed| failed.name.clone()));
            let codes = codes
                .iter()
                .map(|one| format!("{} {}", one.code, one.message));
            texts.extend(codes);
        }
        NodeKind::Evidence { content, .. } => match content {
            EvidenceContent::Text { text } => texts.push(text.clone()),
            EvidenceContent::File { file }
            | EvidenceContent::Drawing {
                source: Source::File { file, .. },
                ..
            } => texts.extend(files.get(file).cloned()),
            EvidenceContent::Drawing {
                source: Source::Query { .. },
                ..
            } => {}
        },
        _ => {}
    }
    texts
}

/// What is in a file. Why it was refused and the problems of the load generator are codes.
fn contents_of(file: &FileWords) -> Vec<&str> {
    match &file.outcome {
        Some(ReadOutcome::Metrics(read)) => read.columns.iter().map(String::as_str).collect(),
        Some(ReadOutcome::Log(read)) => read.messages.iter().map(|it| it.text.as_str()).collect(),
        Some(ReadOutcome::Jtl(_) | ReadOutcome::Jmx(_) | ReadOutcome::Refused(_)) | None => {
            Vec::new()
        }
    }
}

impl Service {
    /// Cards as the person asking sees them, and for editors files too. Those with every word in
    /// their name come first, then the newest.
    pub async fn search(
        &self,
        context: &AuthContext,
        project: ProjectId,
        typed: &str,
    ) -> Result<Found> {
        let role = self
            .require_project_role(context, project, Role::View)
            .await?
            .role;
        let is_client = role == Role::View;
        let Some(search) = Search::new(typed) else {
            return Ok(Found::default());
        };
        let files = if is_client {
            Vec::new()
        } else {
            self.store.file_words(project).await?
        };
        let names = files.iter().map(|file| (file.id, file.name.clone()));
        let names: BTreeMap<FileId, String> = names.collect();
        let viewer = if is_client {
            Viewer::Client
        } else {
            Viewer::Team(context.user())
        };

        let mut places: BTreeMap<RunId, Place> = BTreeMap::new();
        let mut cards = Vec::new();
        for campaign in self.store.campaigns(project).await? {
            for (run, _) in self.store.runs(campaign.id).await? {
                let place = Place {
                    campaign: campaign.name.clone(),
                    number: run.number,
                    run: run.name,
                };
                places.insert(run.id, place);
            }
            let board = visible_to(&self.store.board(campaign.id).await?, viewer);
            for node in board.nodes().values() {
                let texts = texts_of(node, &names);
                let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
                let runs = node.content.kind.about_runs().into_iter();
                let runs = runs.filter_map(|run| places.get(&run)?.run.as_deref());
                let around: Vec<&str> = runs.chain([campaign.name.as_str()]).collect();
                let found = search.find(Searched {
                    name: &node.content.title,
                    texts: &texts,
                    places: &around,
                });
                let Some(found) = found else { continue };
                let card = FoundCard {
                    id: node.id,
                    title: node.content.title.clone(),
                    kind: kind_of(&node.content.kind),
                    campaign: campaign.id,
                    campaign_name: campaign.name.clone(),
                    line: found.line,
                };
                cards.push((Reverse(found.in_name), Reverse(node.added.at), card));
            }
        }
        cards.sort_by_key(|(in_name, at, _)| (*in_name, *at));

        let mut found_files = Vec::new();
        // A picture is found through the card that shows it, which not everyone may see.
        for file in files.iter().filter(|file| file.kind != FileKind::Picture) {
            let Some(place) = places.get(&file.run) else {
                continue;
            };
            let run = place.run.as_deref().into_iter();
            let around: Vec<&str> = run.chain([place.campaign.as_str()]).collect();
            let found = search.find(Searched {
                name: &file.name,
                texts: &contents_of(file),
                places: &around,
            });
            let Some(found) = found else { continue };
            let one = FoundFile {
                id: file.id,
                name: file.name.clone(),
                kind: file.kind,
                run: file.run,
                run_number: place.number,
                run_name: place.run.clone(),
                campaign_name: place.campaign.clone(),
                line: found.line,
            };
            found_files.push((Reverse(found.in_name), one));
        }
        // They come with the newest first, and stay so.
        found_files.sort_by_key(|(in_name, _)| *in_name);

        Ok(Found {
            more: cards.len() > MOST || found_files.len() > MOST,
            cards: cards
                .into_iter()
                .take(MOST)
                .map(|(.., card)| card)
                .collect(),
            files: found_files
                .into_iter()
                .take(MOST)
                .map(|(_, file)| file)
                .collect(),
        })
    }
}
