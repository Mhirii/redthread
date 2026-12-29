//! Works out what the script of a run and its results say together.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek};
use std::sync::Arc;

use redthread_core::{
    CheckedDependency, ChosenLabel, DependencyCheck, ElementId, ElementRows, ElementVariables,
    FileId, FileKind, GuessedLabel, PART_SIZE, ScriptProblem, ScriptProblemKind, ScriptRefusal,
    ScriptResults, Skipped, UnmatchedLabel, UnmatchedReason, WithoutSource,
};
use redthread_ingest::jmx::{self, Jmx};
use redthread_ingest::{Error, jtl};
use redthread_script::{
    Answer as ScriptAnswer, Answers, Checked, Checker, Dependencies, Labels, Match, Matcher,
    ProblemKind, Reason, Script, unpacked,
};
use redthread_storage::{
    Bytes, Corrections, Matching, MatchingFile, MatchingId, ObjectError, StorageError,
};
use sha2::{Digest, Sha256};
use tracing::Instrument;
use uuid::Uuid;

use crate::operator::WorkerJobs;
use crate::reading::{End, MOST_STARTS, Signals, Trouble, jtl_settings, wait_after};

/// Different unmatched labels that are kept, as for one file.
const MOST_LABELS: usize = 1_000;

/// What a run gives, or why it gives nothing.
type Answer = Result<ScriptResults, ScriptRefusal>;

impl WorkerJobs {
    pub(crate) async fn match_run(&self, id: MatchingId) -> Result<(), StorageError> {
        let Some(matching) = self.store.begin_matching(id, MOST_STARTS).await? else {
            return Ok(());
        };
        if matching.starts > MOST_STARTS {
            tracing::error!(run = %id.run, "gave up a run that never came to an end");
            return Ok(());
        }
        let unused = if matching.files.iter().any(|file| file.kind == FileKind::Jmx) {
            tracing::info!(run = %id.run, files = matching.files.len(), "matching started");
            let signals = Signals::default();
            let work = self.match_files(&matching, &signals);
            let wanted = || self.store.matching_is_wanted(id);
            let done = match self.until_stopped(work, wanted, &signals).await? {
                End::Outdated => return Ok(()),
                End::Stopped => {
                    tracing::info!(run = %id.run, "matching handed back");
                    return self.store.hand_back_matching(id).await;
                }
                // Not a part of the work, which can end halfway and would leave a rest in S3.
                End::Done(Ok(Ok(answer))) => self.keep(&matching, answer).await.map(Ok),
                End::Done(Ok(Err(refusal))) => Ok(Err(refusal)),
                End::Done(Err(trouble)) => Err(trouble),
            };
            match done {
                Ok(kept) => {
                    let answer = kept.as_deref();
                    let unused = self.store.finish_matching(id, answer).await?;
                    let found = if kept.is_ok() {
                        "results"
                    } else {
                        "no results"
                    };
                    tracing::info!(run = %id.run, found, "matching done");
                    unused
                }
                Err(trouble) => {
                    let wait = wait_after(matching.starts);
                    if let Some(wait) = wait {
                        let seconds = wait.as_secs();
                        tracing::warn!(run = %id.run, error = %trouble, seconds, "a run is matched again later");
                    } else {
                        tracing::error!(run = %id.run, error = %trouble, "gave up matching a run");
                    }
                    return self.store.fail_matching(id, wait).await;
                }
            }
        } else {
            self.store.drop_matching(id).await?
        };
        if let Some(unused) = unused
            && let Err(error) = self.objects.delete(&unused).await
        {
            tracing::warn!(run = %id.run, %error, "old script results are left in S3");
        }
        Ok(())
    }

    /// Stores the answer in S3, and returns its key.
    async fn keep(&self, matching: &Matching, answer: ScriptResults) -> Result<String, Trouble> {
        let text = tokio::task::spawn_blocking(move || serde_json::to_vec(&answer)).await?;
        // Only fails for types that JSON can't hold.
        let text = Bytes::from(text.map_err(|_| Trouble::Panicked)?);
        let run = matching.id.run;
        let key = format!("{}/scripts/{run}/{}", matching.project, Uuid::new_v4());
        let sending = async {
            let upload = self.objects.start(&key).await?;
            let sent = self.send(&key, &upload, &text).await;
            if sent.is_err()
                && let Err(error) = self.objects.abandon(&key, &upload).await
            {
                tracing::warn!(%run, %error, "a part of the script results is left in S3");
            }
            sent
        };
        sending
            .instrument(tracing::info_span!("store result"))
            .await?;
        Ok(key)
    }

    async fn send(&self, key: &str, upload: &str, text: &Bytes) -> Result<(), ObjectError> {
        let size = usize::try_from(PART_SIZE).unwrap_or(usize::MAX);
        let mut tags = Vec::new();
        for (number, start) in (1..).zip((0..text.len()).step_by(size)) {
            let part = text.slice(start..text.len().min(start + size));
            let tag = self.objects.send_part(key, upload, number, part).await?;
            tags.push((number, tag));
        }
        self.objects.finish(key, upload, &tags).await
    }

    pub(crate) async fn read_scripts(
        &self,
        files: &[MatchingFile],
        signals: &Signals,
    ) -> Result<Vec<ScriptFile>, Trouble> {
        let mut scripts = Vec::new();
        for file in files.iter().filter(|file| file.kind == FileKind::Jmx) {
            let limits = self.reading.jmx;
            let read = self.open(file, signals, move |input| jmx::read(input, &limits));
            let jmx = read.await?;
            scripts.push(ScriptFile {
                id: file.id,
                name: file.name.clone(),
                chosen: file.main_script,
                jmx,
            });
        }
        Ok(scripts)
    }

    async fn match_files(&self, matching: &Matching, signals: &Signals) -> Result<Answer, Trouble> {
        let files = &matching.files;
        let corrections = matching.corrections.clone();
        let scripts = self.read_scripts(files, signals).await?;
        let made = tokio::task::spawn_blocking(move || Model::new(scripts, corrections)).await?;
        let model = match made {
            Ok(model) => Arc::new(model),
            Err(refusal) => return Ok(Err(refusal)),
        };
        let mut totals = Totals::default();
        for file in files.iter().filter(|file| file.kind == FileKind::Jtl) {
            let settings = jtl_settings(&file.settings, self.reading.jtl);
            let model = Arc::clone(&model);
            let read = self.open(file, signals, move |input| {
                model.match_results(input, &settings)
            });
            totals.add(read.await?);
        }
        let answer = tokio::task::spawn_blocking(move || model.answer(totals)).await?;
        Ok(Ok(answer))
    }
}

pub(crate) struct ScriptFile {
    id: FileId,
    name: String,
    chosen: bool,
    jmx: Jmx,
}

impl ScriptFile {
    /// A hash of what it says, however it was packed.
    pub(crate) fn content(&self) -> String {
        let hash = Sha256::digest(format!("{:?}", self.jmx.elements));
        hash.iter()
            .fold(String::new(), |text, byte| format!("{text}{byte:02x}"))
    }
}

/// The script of a run with everything it includes.
pub(crate) struct Model {
    main: FileId,
    pub(crate) script: Script,
    pub(crate) dependencies: Dependencies,
    pub(crate) corrections: Corrections,
}

/// What the results of a run add up to.
#[derive(Default)]
struct Totals {
    /// Matched and guessed rows.
    rows: HashMap<ElementId, (u64, u64)>,
    unmatched: BTreeMap<(String, UnmatchedReason), u64>,
    unlisted: u64,
    guesses: BTreeMap<(String, ElementId), u64>,
    hidden: HashSet<ElementId>,
    checks: Vec<DependencyCheck>,
    skipped: BTreeMap<(ElementId, ElementId), u64>,
    without_thread: u64,
}

impl Model {
    pub(crate) fn new(
        mut scripts: Vec<ScriptFile>,
        corrections: Corrections,
    ) -> Result<Self, ScriptRefusal> {
        let at = main_script(&scripts)?;
        let main = scripts.remove(at);
        // The newest first, so a corrected file replaces the one before it.
        let included: Vec<(String, Jmx)> = scripts
            .into_iter()
            .rev()
            .map(|file| (unpacked(&file.name).to_owned(), file.jmx))
            .collect();
        let answers: Answers = corrections
            .scripts
            .iter()
            .map(|it| {
                let (reads, sets) = (it.reads.clone(), it.sets.clone());
                (it.content_hash.clone(), ScriptAnswer { reads, sets })
            })
            .collect();
        let script = Script::with_answers(&main.jmx, &included, &answers).map_err(|error| {
            let script = main.id;
            match error {
                redthread_script::Error::RunsItself { line } => {
                    ScriptRefusal::RunsItself { script, line }
                }
                redthread_script::Error::TooDeep { line, limit } => ScriptRefusal::TooDeep {
                    script,
                    line,
                    limit: limit as u64,
                },
                redthread_script::Error::TooLarge => ScriptRefusal::TooLarge { script },
            }
        })?;
        let dependencies = Dependencies::new(&script);
        Ok(Self {
            main: main.id,
            script,
            dependencies,
            corrections,
        })
    }

    fn match_results(
        &self,
        input: impl Read + Seek,
        settings: &jtl::Settings,
    ) -> Result<Totals, Error> {
        let mut matcher = Matcher::new(&self.script);
        matcher.choose(self.corrections.labels.iter().cloned());
        let mut checker = Checker::new(&self.script, &self.dependencies);
        let mut totals = Totals::default();
        let mut number = 0;
        let mut count = |row, answer, checker: &mut Checker| {
            match answer {
                Match::Matched(element) => totals.rows.entry(element).or_default().0 += 1,
                Match::Guessed(element) => totals.rows.entry(element).or_default().1 += 1,
                Match::Unmatched(_) => {}
            }
            checker.answer(row, answer, &mut |_| {});
        };
        jtl::read(input, settings, |row| {
            checker.row(number, row);
            matcher.row(number, row, &mut |row, answer| {
                count(row, answer, &mut checker)
            });
            number += 1;
        })?;
        let labels = matcher.finish(&mut |row, answer| count(row, answer, &mut checker));
        let checked = checker.finish(&labels.hidden);
        totals.add_file(labels, checked);
        Ok(totals)
    }

    fn answer(&self, totals: Totals) -> ScriptResults {
        let script = &self.script;
        let mut hidden = totals.hidden;
        hidden.retain(|element| !totals.rows.contains_key(element));
        let mut unmatched: Vec<UnmatchedLabel> = totals
            .unmatched
            .into_iter()
            .map(|((label, reason), rows)| UnmatchedLabel {
                label,
                reason,
                rows,
            })
            .collect();
        unmatched.sort_by_key(|label| Reverse(label.rows));
        let mut guesses: Vec<GuessedLabel> = totals
            .guesses
            .into_iter()
            .map(|((label, element), rows)| GuessedLabel {
                label,
                element,
                rows,
            })
            .collect();
        guesses.sort_by_key(|label| Reverse(label.rows));
        guesses.truncate(MOST_LABELS);
        let cut = unmatched.split_off(unmatched.len().min(MOST_LABELS));
        ScriptResults {
            script: self.main,
            elements: script
                .elements
                .iter()
                .map(|element| {
                    let (matched, guessed) =
                        totals.rows.get(&element.id).copied().unwrap_or_default();
                    ElementRows {
                        element: element.clone(),
                        matched,
                        guessed,
                    }
                })
                .collect(),
            load: script.load.clone(),
            assertions: script.assertions.clone(),
            variables: variables(script),
            dependencies: self
                .dependencies
                .list
                .iter()
                .enumerate()
                .map(|(at, dependency)| {
                    let counts = totals.checks.get(at).copied();
                    let counts = counts.unwrap_or_else(|| DependencyCheck::new(dependency.id));
                    let check = counts.result();
                    let answers = &self.corrections.dependencies;
                    let said = answers.iter().find(|(id, _)| *id == dependency.id);
                    let said = said.map(|(_, holds)| *holds);
                    CheckedDependency {
                        dependency: dependency.clone(),
                        counts,
                        check,
                        guess: said.is_none() && dependency.is_guess(check),
                        said,
                    }
                })
                .collect(),
            without_source: self
                .dependencies
                .without_source
                .iter()
                .map(|one| WithoutSource {
                    element: one.element,
                    variable: one.variable.clone(),
                })
                .collect(),
            unfollowed: self.dependencies.left_out,
            skipped: totals
                .skipped
                .into_iter()
                .map(|((element, because_of), times)| Skipped {
                    element,
                    because_of,
                    times,
                })
                .collect(),
            unlisted: totals.unlisted + cut.iter().map(|label| label.rows).sum::<u64>(),
            unmatched,
            guesses,
            chosen: self
                .corrections
                .labels
                .iter()
                // One for another version of the script doesn't count here.
                .filter(|(_, element)| script.elements.iter().any(|one| one.id == *element))
                .map(|(label, element)| ChosenLabel {
                    label: label.clone(),
                    element: *element,
                })
                .collect(),
            hidden: script
                .elements
                .iter()
                .map(|element| element.id)
                .filter(|id| hidden.contains(id))
                .collect(),
            without_thread: totals.without_thread,
            gaps: script.gaps.clone(),
            problems: script
                .problems
                .iter()
                .map(|problem| ScriptProblem {
                    element: problem.element,
                    file: problem.file.clone(),
                    kind: match problem.kind {
                        ProblemKind::MissingFile => ScriptProblemKind::MissingFile,
                        ProblemKind::NoFragment => ScriptProblemKind::NoFragment,
                        ProblemKind::MissingModule => ScriptProblemKind::MissingModule,
                        ProblemKind::UnknownVariable => ScriptProblemKind::UnknownVariable,
                    },
                })
                .collect(),
        }
    }
}

impl Totals {
    fn add_file(&mut self, labels: Labels, checked: Checked) {
        for one in labels.unmatched_labels {
            let reason = match one.reason {
                Reason::UnknownGroup => UnmatchedReason::UnknownGroup,
                Reason::OtherGroup => UnmatchedReason::OtherGroup,
                Reason::Disabled => UnmatchedReason::Disabled,
                Reason::OtherKind => UnmatchedReason::OtherKind,
                Reason::UnknownName => UnmatchedReason::UnknownName,
                Reason::TooMuchWork => UnmatchedReason::TooMuchWork,
            };
            self.unmatched.insert((one.label, reason), one.rows);
        }
        self.unlisted += labels.unlisted;
        for one in labels.guesses {
            self.guesses.insert((one.label, one.element), one.rows);
        }
        self.hidden.extend(labels.hidden);
        self.checks = checked.checks;
        for one in checked.skipped {
            *self
                .skipped
                .entry((one.element, one.because_of))
                .or_default() += one.times;
        }
        self.without_thread += checked.without_thread;
    }

    /// Adds the results of another file.
    fn add(&mut self, other: Self) {
        for (element, (matched, guessed)) in other.rows {
            let own = self.rows.entry(element).or_default();
            own.0 += matched;
            own.1 += guessed;
        }
        for (label, rows) in other.unmatched {
            *self.unmatched.entry(label).or_default() += rows;
        }
        for (label, rows) in other.guesses {
            *self.guesses.entry(label).or_default() += rows;
        }
        for (pair, times) in other.skipped {
            *self.skipped.entry(pair).or_default() += times;
        }
        if self.checks.is_empty() {
            self.checks = other.checks;
        } else {
            for (own, other) in self.checks.iter_mut().zip(&other.checks) {
                own.add(other);
            }
        }
        self.unlisted += other.unlisted;
        self.hidden.extend(other.hidden);
        self.without_thread += other.without_thread;
    }
}

/// The chosen one, or else the one that JMeter must have started.
fn main_script(scripts: &[ScriptFile]) -> Result<usize, ScriptRefusal> {
    if let Some(at) = scripts.iter().position(|file| file.chosen) {
        return Ok(at);
    }
    let names: Vec<(&str, &Jmx)> = scripts
        .iter()
        .map(|file| (file.name.as_str(), &file.jmx))
        .collect();
    redthread_script::main_script(&names).map_err(|possible| ScriptRefusal::ChooseMain {
        scripts: possible.iter().map(|&at| scripts[at].id).collect(),
    })
}

fn variables(script: &Script) -> Vec<ElementVariables> {
    script
        .uses
        .iter()
        .map(|one| {
            let mut reads: Vec<String> =
                one.reads.iter().map(|read| read.variable.clone()).collect();
            let mut sets: Vec<String> = one
                .before
                .iter()
                .chain(&one.after)
                .map(|set| set.variable.clone())
                .collect();
            for names in [&mut reads, &mut sets] {
                names.sort_unstable();
                names.dedup();
            }
            ElementVariables {
                element: one.element,
                reads,
                sets,
            }
        })
        .collect()
}
