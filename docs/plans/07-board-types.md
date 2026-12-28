# 7. Board types and op log format

Status: done

## Goal

Fix what a board is made of, every change that can be made to it, and how changes are stored and undone. Tasks 8 and 9 build on it, and stored history can't be rewritten later.

## Decisions to approve

The managing session approved all eleven on the night of 2026-12-28, as Ahmed had asked it to decide while he slept. They are his to review. 7, 9 and 11 are the ones he is most likely to have an opinion on, so each sits in one place in the code.

It decided two more things later that night, also for Ahmed to review:

- **Time left out of the numbers.** A hypothesis or root cause can name a run and a time window whose results can't be trusted. It counts only while the card is confirmed. A person sets it; an AI or algorithm can only propose it, because it changes numbers a client reads.
- **Links to a ruled out card** stay allowed in `core`. The screen refuses them.

Recommended choices, each explained further down. **All but 6 change something the docs say today.**

1. **`apply` takes the whole record, and rules are checked once.** It needs who and when, not only the op. Rules are checked when a change is made. Replaying old history doesn't check them again, so a stricter rule later never breaks an old board.
2. **Proposals are part of the log, and hold a list of ops.** `domain.md` wants accepting and denying to be undoable, and only what is in the log can be undone. "Add this hypothesis and connect it" is one decision but several changes.
3. **Proposals and discussions about a public card stay internal.** `domain.md` says they take the visibility of what they are about. That would show clients unverified text, which the publishing rule forbids.
4. **`Timestamp` is a small type of our own in `core`, in milliseconds.** `jiff` declares a dependency that reaches `tokio`, so the architecture test refuses it, like `uuid`. `service` converts. Everything else keeps `jiff`.
5. **The [eight points](#the-eight-points-from-the-design)** from the design.
6. **Undo never makes anything public.** A removed public card comes back as internal.
7. **A few direct writes for AIs and algorithms.** `domain.md` makes everything a proposal except symptoms. An AI may also fill a field someone left open, as the design asks, add a note and make something less visible, as `mcp.md` has it, and write report text. An algorithm may also add the problem a symptom goes in, update measurements and write report text. Neither can replace what a person wrote.
8. **A run is optional on evidence**, like the time. The docs say exactly one, but a pasted screenshot has none until someone or something works it out.
9. **Notes start private**, as in the design. The docs start everything as internal.
10. **Undo stops when someone changed the same part of an item**, not anything on it. The parts are its content with its verification, its place, and its level. A colleague moving a card shouldn't stop you from undoing its title.
11. **An AI with the `approve` permission may confirm a hypothesis or a root cause.** The design says an AI never confirms by itself. But v0 must go from upload to report using only MCP, and the report only holds confirmed things. The permission is off until a user turns it on.

## The eight points from the design

| # | Point | Choice | Why |
|---|---|---|---|
| 1 | Problem | Its own type with a name and an optional place. Each card holds the ID of its problem, evidence holds none. Merging is one op. | A card holding one ID can't be in two problems. Merging as several ops would get stuck on private cards the person can't see. |
| 2 | Position | `Option<Place>`, relative to the problem, in whole board units. Empty: the board arranges it. Set: a person placed it. | Arranging writes nothing. Whole numbers come back from storage exactly as they went in. |
| 3 | Evidence spec | The kind of drawing, plus what to read: a file with lines, columns and a time range, or a query on the run. Freehand strokes are kept beside it. | No field holds a value, so an AI can't send one. One shape for all eight kinds, because the code that reads these files comes in tasks 10 and 14 to 16. |
| 4 | Takes no side | A third evidence link, `about`, next to `supports` and `contradicts`. | Keeps the names in use. It also attaches a file to a question it doesn't answer. |
| 5 | Filled in by the AI | A mark with three values, `open`, `ai` and `person`, on the sentence and on the side. Time keeps `TimeSource`. | Confirming is saving the same value as a person, so it needs no op of its own. |
| 6 | Recommendation | Status `open`, `done` or `worked`, an effort in words, and a list of values before and after. | "Half an hour" and "not tested" are what the design shows, and nothing computes with them. |
| 7 | Answer | Text, who gave it and when. A question is closed when it has one, or an `answers` link. An AI's suggested answer is a normal proposal. | One way to suggest things, one way to accept them. |
| 8 | Report paragraph | Stored with the board, changed through ops. Holds its text, its cards, the board position it was written from, and who edited it. | Undo, history and "a card behind this changed" then work without extra code. |

**Loose files** are evidence without links. Nothing else is needed.

**"Check again"** isn't stored. A confirmed card needs it when a `contradicts` link is newer than its confirmation. Confirming again clears it.

## In scope

| What | Where |
|---|---|
| Types, ops, rules, undo, proposal checks, reading and writing the stored format | `crates/core/src/`, in a new `board/` folder, and `time.rs` |
| Tests, and one file of stored records that must stay readable for ever | `crates/core/tests/`, `crates/core/src/board/` |
| TypeScript types, and the test that keeps them up to date | `web/src/generated/board/`, `crates/core/typescript.rs` |
| The API's type test skips folders, because it fails on the new one | `crates/api/src/generated.rs`, one line |
| Dependencies | `Cargo.toml`, `Cargo.lock`, `crates/core/Cargo.toml` |
| Docs | `docs/domain.md`, `docs/product.md`, `docs/decisions.md`, `docs/quality.md`, `docs/tasks.md`, `crates/core/CLAUDE.md` |

**Dependencies.** `core` gets `serde_json`, already in the repo; it reaches none of the refused crates. For tests only: `ts-rs`, already in the repo, and `proptest` 1.12.0 (MIT or Apache-2.0), the version task 3 already uses on its branch.

**How the types reach TypeScript.** `core` can't depend on `ts-rs`, which reaches `tokio`. Test-only dependencies are allowed, so the types derive it only when tests are built. The code that writes the files sits in `crates/core/typescript.rs`, outside `src/`, because it touches the disk and only tests use it.

## Out of scope

| Not here | Done in |
|---|---|
| `visible_to`, its leak and publish tests, history and live updates without hidden changes, viewers' own position numbers | Task 9 |
| Tables, the campaign lock that hands out positions, saving a batch in one transaction, loading the records undo needs | Task 9 |
| Checking roles, and that a run, file or script element belongs to the campaign | Task 9. `core` can't see them. |
| Arranging cards, the fake backend, every screen | Task 8 |
| Filling symptoms from detection, and reading run data for a drawing | Task 10 |
| MCP tools, the request queue, Reconcile and what each of its suggestions contains | Task 11 |
| Red threads. The confirmed statuses and links they need are here. | Task 12 |
| What goes in the report, exports | Task 12 |
| Reading logs, metrics and screenshots for a drawing | Tasks 14, 15 and 16 |
| `ScriptElement`, `ElementKind`, load model | Task 3 |
| `Dependency`, `Provenance`, `JtlCheck`, `ScriptGap` | Task 4 |
| Banishing and obliterating a project | No task has it. See [Noticed](#noticed-not-done). |

## The types

`+` marks what is in neither `docs/` nor `design/`.

```rust
// IDs, like the existing ones: CampaignId, RunId, FileId, ElementId, DependencyId,
// ProblemId, NodeId, LinkId, ParagraphId, ProposalId, BatchId (+)

pub struct Timestamp(i64);  // milliseconds since 1970, UTC
pub struct Millis(pub u64);
pub struct Ratio(u32);      // in millionths, never above 1. Was f64.
pub struct Seq(pub u64);    // position in the campaign's log
pub struct TimeWindow { start: Timestamp, end: Timestamp }  // end is never before start

pub enum Actor {
    Person { user: UserId },                     // signed in to the app
    Agent { name: String, on_behalf_of: UserId },
    Algorithm { name: String, version: String, started_by: Option<UserId> },
}
pub struct Stamp { by: Actor, at: Timestamp, seq: Seq }
pub struct Verification { by: UserId, at: Timestamp }

pub struct Board {
    seq: Seq,
    problems: BTreeMap<ProblemId, Problem>,
    nodes: BTreeMap<NodeId, Node>,
    links: BTreeMap<LinkId, Link>,
    paragraphs: BTreeMap<ParagraphId, Paragraph>,
    proposals: BTreeMap<ProposalId, Proposal>,
}

pub enum Visibility<T> {
    Private { owner: UserId },
    Internal,
    Public { shown: T, verified: Verification },  // the last verified version
}

pub struct Problem {
    id: ProblemId,
    name: String,
    place: Option<Place>,          // on the board
    visibility: Visibility<String>, // starts internal, never Private
    verified: Option<Verification>,
    content_seq: Seq,              // + when the name last changed
}
pub struct Place { x: i32, y: i32 }

pub struct Node {
    id: NodeId,
    added: Stamp,
    suggested_by: Option<Actor>,    // + the author of the accepted proposal, for the robot icon
    home: Option<Home>,             // None for evidence only
    visibility: Visibility<NodeContent>,
    verified: Option<Verification>, // of the content below
    content: NodeContent,
    content_seq: Seq,               // + when the content last changed
}
pub struct Home { problem: ProblemId, place: Option<Place> }
pub struct NodeContent { title: String, body: String, kind: NodeKind }

pub enum NodeKind {
    Symptom { run: RunId, time: Option<ObservedTime>, measured: Option<Measured>,
              consequences: Vec<Consequence> },
    Evidence { run: Option<RunId>, time: Option<ObservedTime>, content: EvidenceContent,
               strokes: Vec<Stroke>, body_by: Filled },
    Hypothesis { runs: BTreeSet<RunId>, status: HypothesisStatus, would_settle: String,
                 left_out: Option<LeftOut> },
    RootCause { runs: BTreeSet<RunId>, confirmed: Option<Stamp>, left_out: Option<LeftOut> },
    Recommendation { status: FixStatus, effort: String, values: Vec<BeforeAfter> },
    Change { after: Option<RunId>, before: Option<RunId>, values: Vec<BeforeAfter> },
    OpenQuestion { impact: u8, answer: Option<Answer> }, // 0 to 100, sorts questions
    Note,
}

pub enum HypothesisStatus {
    Open,
    Confirmed { by: Stamp },
    RuledOut { reason: String, by: Stamp },
}
/// Results that can't be trusted. Counts only while the card is confirmed.
pub struct LeftOut { run: RunId, window: TimeWindow }
pub enum FixStatus { Open, Done, Worked }
pub struct BeforeAfter { what: String, before: String, after: String }
pub struct Answer { text: String, by: Stamp }
pub enum Filled { Open, Ai { agent: String }, Person }

pub enum TimeSource { Data, Human, InheritedFromCard, FileName, Ai }
pub struct ObservedTime { window: TimeWindow, source: TimeSource }

/// The number on a symptom, its limit, and one value per run for the small line.
pub struct Measured { metric: String, value: Amount, limit: Option<Amount>,
                      per_run: Vec<(RunId, Amount)> }
pub enum Amount { Time(Millis), Share(Ratio), PerSecond { thousandths: u64 } }
pub struct Consequence { element: ElementId, failed_samples: u64, via: Vec<DependencyId> }

pub enum EvidenceContent {
    File { file: FileId },          // shown as it is, such as a screenshot
    Drawing { kind: DrawingKind, source: Source },
    Text { text: String },
}
pub enum DrawingKind { Curve, Log, Trace, Values, Bars, Heat, Plan, Code }
pub enum Source {
    File { file: FileId, lines: Vec<Lines>, columns: Vec<String>, window: Option<TimeWindow>,
           highlight: Vec<Lines> },  // + highlight: the red lines in the design
    Query { sql: String },
}
pub struct Lines { first: u64, last: u64 }
pub struct Stroke(Vec<Point>);
pub struct Point { x: u16, y: u16 }  // tenths of the 288 by 152 drawing

pub enum LinkKind { Supports, Contradicts, About, Causes, Fixes, Answers, Recurs, Affects }
pub struct Link {
    id: LinkId,
    added: Stamp,
    suggested_by: Option<Actor>, // +
    from: NodeId,
    to: NodeId,
    visibility: Visibility<LinkContent>,
    verified: Option<Verification>,
    content: LinkContent,
    content_seq: Seq,
}
pub struct LinkContent { kind: LinkKind, rationale: String, side_by: Filled }

pub enum ReportVersion { Internal, Client }
pub enum Section {
    Summary,
    HowWeTested,
    Results { run: RunId, scenario: Option<ElementId> },
    Finding { cause: NodeId },
    Recommendation { node: NodeId },
}
pub struct Paragraph {
    id: ParagraphId,
    version: ReportVersion,
    section: Section,
    order: u32,
    text: String,
    rests_on: BTreeSet<NodeId>,
    written_from: Seq,
    edited_by: Option<UserId>, // set once a person changes it
    content_seq: Seq,          // + when the text last changed
}
```

**No fractions are stored.** Reading them back can change the last digit, and then a replayed board no longer equals the stored one.

**Fields beyond the eight points**, which the design shows and the schema lacks:

- `measured` on a symptom: "4.2 s", "2.2 s over the SLA", and the line over all runs
- `would_settle` on a hypothesis: "what would settle it" in the opened card
- `values` on a change: "20" to "50"

Metrics such as memory need another kind of `Amount`. Task 15 adds it.

**Types without behaviour**, so that the fake backend in task 8 uses the real ones: `Message`, `Target`, `AgentRequest`, `RequestKind` and `RequestStatus`, as in `domain.md`, with an ID and a time added.

## The ops

Each op does one thing, so history can name it and the rules can say who may do it. `SetNodeKind` from the sketch is split up, because it could turn anything into anything.

```rust
pub enum Op {
    // Problems
    AddProblem { id: ProblemId, name: String, place: Option<Place> },
    RenameProblem { id: ProblemId, name: String },
    PlaceProblem { id: ProblemId, place: Option<Place> },
    /// Moves every card of `from` into `into`, clears their places, removes `from`.
    MergeProblems { from: ProblemId, into: ProblemId },

    // Cards and evidence
    AddNode { id: NodeId, home: Option<Home>, level: Level, content: NodeContent },
    EditNode { id: NodeId, title: Option<String>, body: Option<String> },
    /// Without a place, the board arranges the card again.
    MoveNode { id: NodeId, home: Home },
    /// Removes its links too.
    RemoveNode { id: NodeId },
    SetHypothesis { id: NodeId, verdict: Verdict },
    SetCause { id: NodeId, confirmed: bool },
    /// Hypothesis to root cause, or back. The result is open again.
    SetRole { id: NodeId, role: Role },
    SetRuns { id: NodeId, runs: BTreeSet<RunId> },
    SetWouldSettle { id: NodeId, text: String },
    SetLeftOut { id: NodeId, left_out: Option<LeftOut> },
    SetTime { id: NodeId, time: Option<ObservedTime> },
    SetFindings { id: NodeId, measured: Option<Measured>, consequences: Vec<Consequence> },
    SetEvidence { id: NodeId, run: Option<RunId>, content: EvidenceContent, strokes: Vec<Stroke> },
    SetRecommendation { id: NodeId, status: FixStatus, effort: String, values: Vec<BeforeAfter> },
    SetChange { id: NodeId, after: Option<RunId>, before: Option<RunId>, values: Vec<BeforeAfter> },
    AnswerQuestion { id: NodeId, text: Option<String> },

    // Links
    AddLink { id: LinkId, from: NodeId, to: NodeId, level: Level, content: LinkContent },
    EditLink { id: LinkId, rationale: String },
    SetSide { id: LinkId, side: Side },
    RemoveLink { id: LinkId },

    // Visibility
    Verify { item: ItemId },
    Publish { item: ItemId },
    SetLevel { item: ItemId, level: Level },

    // Proposals
    Propose { id: ProposalId, ops: Vec<Op>, reason: String, publish_case: Option<PublishCase> },
    DecideProposal { id: ProposalId, accepted: bool },

    // Report
    WriteParagraph { id: ParagraphId, version: ReportVersion, section: Section, order: u32,
                     text: String, rests_on: BTreeSet<NodeId> },
    RemoveParagraph { id: ParagraphId },

    /// Puts things back. Only undo and redo create it.
    Restore { parts: Vec<Part> },
}

pub enum Level { Internal, Private } // there is no public here on purpose
pub enum ItemId { Problem(ProblemId), Node(NodeId), Link(LinkId) }
pub enum Verdict { Open, Confirmed, RuledOut { reason: String } }
pub enum Role { Hypothesis, RootCause }
pub enum Side { For, Against, Neither }
```

`core` fills in every stamp, owner and mark from the actor, also inside `content`, and `written_from` and `edited_by` on a paragraph. What the caller sends there is ignored, so nobody can claim someone else confirmed a card. The one exception is where a time comes from: the caller may say `Data`, `FileName` or `InheritedFromCard`, but only a person can say `Human`, and an AI's own reading is always `Ai`.

`SetSide` changes the kind of an evidence link: for is `supports`, against is `contradicts`, neither is `about`. `Role` gets another name if it clashes with the one for access rights.

```rust
pub struct OpRecord {
    format: u32,
    campaign: CampaignId,
    seq: Seq,
    at: Timestamp,
    actor: Actor,
    batch: BatchId,        // one action by a person, undone in one step
    batch_kind: BatchKind, // Change, Undo { of }, Redo { of }
    from_proposal: Option<ProposalId>,
    op: Op,
    before: Vec<Part>,     // what it replaced, for undo. Never leaves the server.
}

pub struct Proposal {
    id: ProposalId,
    campaign: CampaignId,
    actor: Actor,
    at: Timestamp,
    base_seq: Seq,
    ops: Vec<Op>,
    reason: String,
    publish_case: Option<PublishCase>, // impact, if_hidden
    status: ProposalStatus,            // Pending, Accepted, Denied
}

pub enum Action { Do(Vec<Op>), Accept(Vec<ProposalId>) } // several for "accept the rest"

/// One touched part of an item, as it was. `None` means it didn't exist.
pub enum Part {
    Problem { id: ProblemId, was: Option<Problem> },
    ProblemName { id: ProblemId, was: String, verified: Option<Verification> },
    ProblemPlace { id: ProblemId, was: Option<Place> },
    Node { id: NodeId, was: Option<Node> },
    NodeContent { id: NodeId, was: NodeContent, verified: Option<Verification> },
    NodeHome { id: NodeId, was: Home },
    NodeLevel { id: NodeId, was: Level },
    Link { id: LinkId, was: Option<Link> },
    LinkContent { id: LinkId, was: LinkContent, verified: Option<Verification> },
    LinkLevel { id: LinkId, was: Level },
    Verified { item: ItemId, was: Option<Verification> },
    Paragraph { id: ParagraphId, was: Option<Paragraph> },
    Proposal { id: ProposalId, was: Option<Proposal> },
}
```

**The functions**

- `change(board, batch, action) -> Result<(Board, Vec<OpRecord>), OpError>` checks every rule and applies all ops or none. `batch` says who, when and which campaign. With `Accept`, `core` takes the ops from the proposals themselves, so nobody can claim that a change was accepted. A `DecideProposal` in `Do` can only deny, and a `Restore` in `Do` is refused.
- `apply(board, record) -> Result<Board, OpError>` replays one record, without checking the rules again. It fails only on a damaged log.
- `undo(board, batch, later, user)` gives the new board and its records, like `change`, or says who changed what since. Redo is the undo of an undo.
- `next_undo` and `next_redo` pick the batch from a user's recent ones.
- `is_stale(board, proposal)`. Stale is worked out, not stored.
- `read_record` and `write_record`.

`before` holds only the parts an op touched. Undo puts those parts back, so it works the same for every op, including future ones.

**`content_seq` only ever goes up**, also when undo brings old content back. Otherwise a proposal written against the undone text would look up to date.

## Who may do what

Checked in `change`. The service checks roles first.

| Who | Directly | Accepts proposals |
|---|---|---|
| Person | Everything | All |
| AI, for a person | Propose. Add a note. Make something less visible. Fill an open sentence, side or time. Write a paragraph no person has edited. | Only with the `approve` permission, and never one that publishes. It can't replace a time set by a person this way either. |
| Algorithm | Propose. Add a problem or a symptom. Update a symptom's findings. Write a paragraph no person has edited. | Never |

Task 11 checks the `approve` permission. Undo and redo are for people only. `SetLeftOut` is direct for people only. Anything not in the table is refused, `RemoveParagraph` by an AI for example.

**Proposals**

- Whoever accepts is the actor: their name goes on the stamps, and they can undo it. The author goes in `suggested_by`. A sentence, side or time from an AI keeps its mark until a person checks it.
- Accepting a request to publish is the click that publishes, so only a person can.
- A proposal can't confirm or rule out a card it adds. It may do so for a card already on the board, as Reconcile does.
- It can't hold `Verify`, another proposal, a decision or a `Restore`, and it can't be empty.
- One about something private can only be decided by the owner, and only the owner can own what it adds as private.
- Only a waiting one that isn't stale can be accepted, and only a waiting one denied.
- When several are accepted together, stale is judged before the first. If one can't be applied, none is.

## Every rule in domain.md

**Type** means the wrong state can't be written down. **Change** means `change` refuses it.

| Rule | Where |
|---|---|
| **Campaigns and runs** | |
| One board per campaign | Type: every record names its campaign |
| Run filter, comparing with the baseline, scripts and injectors per run, roles, `workspace_id` | Tasks 6, 8, 9 and 10 |
| **Visibility** | |
| Three levels | Type |
| New items are internal | Change: `AddNode` and `AddLink` can't create anything public. Notes start private, as in the design. |
| Private: only the owner sees and changes it | Change: anyone else gets the same "not found" as for a missing item. Reading is task 9. |
| Only who added something can make it private | Change. + Otherwise an editor could hide a colleague's card. |
| A link is never more visible than its two cards | Change refuses to publish it before them. Otherwise its level is only an upper limit: task 9 hides a link whenever either card is hidden. |
| A file is never more visible than its item | Tasks 6 and 9, from the cards that use it |
| Public needs verified | Type: `Public` can't exist without the verified version |
| Hypotheses and root causes also need to be confirmed | Change, on `Publish` and on `Verify` of a public one |
| A link is verified once a person accepted it | Change: a link added by a person, or accepted by one, is verified |
| Only a person publishes | Change, whatever the permission |
| Changed public content waits for a person | Type and change: an edit clears `verified`, viewers keep `shown`, `Verify` replaces it |
| The four-part request | Change refuses a proposal that publishes without all four: the item, `reason`, `impact` and `if_hidden`. Not asking again after a no is task 11. |
| The publish dialog | Tasks 8 and 9 |
| Hidden means never sent, and its five consequences | Task 9. Red threads in 12. |
| Problem names could reveal something | + A name is published like a card. A problem without a card you can see doesn't exist for you. |
| **Undo** | |
| Every board change | Change: each op records what it replaced |
| New ops, history never erased | `Restore`, in a batch that names the one it reverses |
| Your own changes, with your AI's | `undo` compares the user behind each actor. Reconcile's measurements belong to whoever started it. |
| A batch is undone together | `BatchId` |
| Stops if someone else changed it | `undo` returns who and what. It compares parts (decision 10). A later `Verify` by someone else counts as a change to the content. If the item is hidden from you, it doesn't say who. |
| Undoing "add" when others linked to the card | + Stops too, or their links would be lost |
| Undoing "add" while the item is public | + Stops. It has to be made internal on purpose first. |
| Undo must leave a valid board | + Undo passes the same checks on the board as any change, or stops. Examples: a card whose problem is gone, a link whose card is gone, a circle, an item that is now private to someone else. |
| Publishing is skipped | `Publish`, `Verify` on a public item, and making a public item internal record nothing to undo |
| Undoing an edit that was verified for viewers since | + They keep what they see. The old content counts as verified only if it is what they see, otherwise a person verifies again. |
| Accepting and denying | Undone like the rest. The proposal waits again. After an undone acceptance its `base_seq` moves to the undo, or it would be stale because of itself. |
| **Deletion** | Not on the board. Every record names its campaign, so all of it can be found and removed. |
| **Nodes** | |
| Fixed types and their fields | Type |
| A symptom has exactly one run | Type |
| A hypothesis or root cause has one or more | Change |
| Every card is in one problem | Type for "at most one", change for "at least one" and "it exists". Evidence isn't a card and is refused a problem. |
| Ruling out needs a reason | Type, and change refuses an empty one |
| Time left out of the numbers | Change: only on hypotheses and root causes, and its run must be one of the card's, also when the runs change. Reopening or ruling out keeps the window, and `LeftOut` counts only when confirmed. It is content, so a public card needs a person to check it again. Computing with it is tasks 10 and 12. |
| New ideas start open | Change: a card can't be added as confirmed |
| **Links** | |
| Allowed pairs | Change, from one table, also in `SetRole` and `SetSide`: a hypothesis that something causes can't become a root cause, and a root cause with a fix can't go back. `about` goes from evidence to a symptom, hypothesis, root cause or question. |
| `causes` is stored as cause to effect, no cycles | Change |
| `recurs` joins two different runs | Change |
| No link to itself, no duplicate | + Change |
| **Red thread** | Computed in task 12, never stored |
| **Time** | |
| A symptom or evidence has a time, or none | Type |
| Where a time comes from | Type. The order of guesses is task 16. |
| An AI never replaces a time set by a person | Change |
| Windows run forwards | Type: the constructor refuses it, also when reading |
| **Authorship** | |
| Who did it, and for whom | Type: only an algorithm can be without a user |
| Algorithms add symptoms, the rest is proposed | Change, see [Who may do what](#who-may-do-what) |
| Accepting records both | `from_proposal`, and `suggested_by` on what it added |
| A changed target makes a proposal stale | `is_stale`: something it touches is gone, or has a `content_seq` above `base_seq`. This covers cards, links, problem names and paragraphs. Moving a card doesn't count. |
| Proposals and messages take the visibility of their subject | Task 9, with decision 3 |
| **History** | |
| Strictly increasing positions | `change` numbers them, `apply` refuses a gap. The lock is task 9. |
| The board is the replayed log | [Tests](#tests) |

**Rules for paragraphs**, from the design. `change` checks the first two:

- They rest only on proven things: symptoms, changes, recommendations, and confirmed hypotheses and root causes. A client paragraph only on public ones. The card named in the section counts too, and must be of the right kind.
- An AI or algorithm can't change one a person edited.
- A paragraph needs a look when one of its cards is gone or its `content_seq` is newer than `written_from`. Task 12 decides what an export does then.

**The client tick in the report** is publishing the card, so nothing more is stored for it.

**Other people's private items.** Merging a problem moves their cards with it, and removing a card removes their links to it. `SetRole` removes those that no longer fit. This is the only way someone else can change them, and nothing tells that person they exist.

**Cycles and duplicates with private links.** A person is only told about links they can see, so a private link of someone else can still close a circle for its owner. The code in task 12 must not loop on one.

**Limits on text**, +: titles 200 characters, other short fields 500, bodies and queries 20,000, strokes 2,000 points per drawing. Only notes may have an empty title.

**`change` also refuses**, +:

- an ID already in use, and merging a problem into itself
- an op on the wrong kind of card or link
- making a problem private
- an empty answer, an impact above 100, `Lines` that run backwards or start at 0, a point outside the drawing
- a query drawing without a run, and a private item from an algorithm nobody started

## How the format can grow

Records are JSON. Op names and field names are fixed text and are never renamed or reused.

- Every record carries `format`, starting at 1. Any change to the format raises it, even a new optional field.
- `read_record` upgrades older records as it reads them. Stored ones are never rewritten.
- A record newer than the server knows is refused with a clear error. During an update, an old server would otherwise drop the new field in silence. So a release first learns to read a new format, and the next one writes it.
- `crates/core/tests/format/v1.jsonl` holds one record per op and the board they give. It is never edited after the merge. A new format adds a file. It changed once after the merge, for `was_checked`, while nothing stored boards yet.
- The stored board is only a copy. When its shape changes, it is rebuilt from the log.

## Acceptance criteria

- [x] Replaying any valid log gives the same board as making the changes, also after a round trip through JSON.
- [x] Undoing then redoing any sequence gives back the same board, apart from positions in the log.
- [x] Undoing a batch gives back the board before it, when nothing in it was public, except that the board remembers a check.
- [x] No undo or redo makes anything public.
- [x] A refused batch changes nothing.
- [x] After any sequence, every link has both its cards, every card its problem, everything public a verified version, and no public idea was published unconfirmed. Links only join allowed pairs, without circles among those everyone on the team sees.
- [x] Every rule given to "Change" and every refusal listed above has a test that breaks it and expects the refusal.
- [x] For every op, a table says whether a person, an AI and an algorithm may do it, with and without a proposal, and a test runs all of it.
- [x] A new op can't be added without a row in that table and in the format file: it doesn't compile, or the test fails.
- [x] Someone else's private item gives exactly the same error as a missing one.
- [x] Undo names who changed what since, and not when it is hidden from the user.
- [x] A record from a newer format is refused with an error that says so.
- [x] The TypeScript types compile, and a test fails when they are out of date.
- [x] The architecture test passes unchanged.

## Tests

| Test | What it proves |
|---|---|
| Property: replay | Random batches by several people, AIs and algorithms, valid and not. Replay equals the live board, directly and through JSON. |
| Property: undo, redo | The undo criteria above, on the same random batches |
| Property: always true | The state rules hold after every step, and a refused batch changes nothing |
| Rules | One test per refusal, and the table of allowed links in full |
| Who may do what | The full table of ops and actors |
| Publishing | Edit after publishing keeps the old version for viewers until a person verifies. An AI with an accepted proposal is still refused. |
| Undo between people | Stops, names the person, hides what it must, and lets through a change to another part. Each sequence found while checking this plan is a test: a card added to a problem before its "add" is undone, a merge redone after a card was added, a link whose card is gone, a circle, a card made private since, a card published since. |
| Time left out | Refused directly from an AI or algorithm, and for a run the card doesn't have. Stops counting when the card is reopened or ruled out, and counts again once confirmed. |
| Proposals | Stale also after an undone edit, not after a move or its own undone acceptance. Several at once. Publish requests with a part missing. |
| Format | The v1 file reads, replays and writes back the same. A newer one is refused. |
| Types | The committed TypeScript is up to date |

The random batches must reach deep states, so the generator picks existing items most of the time. The test also counts how many ops of each kind were accepted, and fails if one never is.

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates). No new check.

## Steps

One pull request.

| # | Step | Who |
|---|---|---|
| 1 | Dependencies, IDs, time, amounts, all types, TypeScript | Sonnet medium, reviewed here |
| 2 | `change` and `apply`, with every rule and its test | The core here, the long list by Sonnet medium |
| 3 | Proposals, undo, redo | Here |
| 4 | Property tests, format file | Here |
| 5 | Docs, evidence | Here |
| 6 | Eight Haiku agents, all with the same instructions, look for sequences that break replay, undo or visibility. Two Sonnet agents prove each one right or wrong. They only read. | Haiku and Sonnet medium |
| 7 | Review by a fresh session | Opus extra |
| 8 | `just merge-check`, pull request | Here |

Only one writes at a time.

### Docs to fix

After the design docs job is merged, because it changes the same files.

| Where | Fix |
|---|---|
| `domain.md` | The schema becomes a short list that points to the code, so it can't go out of date. `about`, evidence without a run, the undo rules, decisions 3 and 7 to 11, and the format rules. |
| `decisions.md` | Decisions 1 to 4, 6 and 9 to 11. Decision 9 changes the line "New items are internal". |
| `product.md` | "AI proposes, humans decide" gets the exceptions of decision 7 |
| `quality.md` | The format file |
| `tasks.md` | Status, and `visible_to` named in task 9 |
| `crates/core/CLAUDE.md` | Never edit a format file. A new op needs its row and its record. Where the front end's tests can read the format file. |

## Risks and assumptions

- **Task 3 also adds types to `core`.** The only overlap is `ElementId` and the list of exports. Whoever merges second rebases.
- **The drawing spec is written before the code that reads files.** It names what to read and nothing more. Limits drawn on a curve, for example, are left to the task that reads it.
- **`before` makes the log bigger**, about double for edits. A board has hundreds of changes, not millions.
- **`change` copies the board once per batch.** Replay changes one board in place.
- **The person type is trusted.** `core` believes that `Actor::Person` is someone signed in to the app. Tasks 9 and 11 must build it only from a browser session, never from an MCP token.
- **The prototype refuses links to ruled out ideas.** The docs and the design text don't, so `core` allows them, and task 8 refuses them on screen.

## Evidence

Checked on 2026-12-28, on macOS. The tests are in `crates/core/tests/board/`, unless another file is named.

| Criterion | How it was shown |
|---|---|
| Replay gives the same board | `replaying_the_log_gives_the_same_board`, directly and through JSON |
| Undo then redo gives the same board | `undoing_and_redoing_a_sequence_gives_back_the_board` |
| Undoing a batch gives the board before | `undo_gives_back_the_board_before` |
| No undo or redo publishes | `undo_and_redo_never_publish`, `what_is_public_is_not_undone` |
| A refused batch changes nothing | `change` gets the board by reference and returns a new one, so it can't. `refused` in `rules.rs` compares it too. |
| The state is valid after any sequence | `the_rules_hold_after_every_step` |
| Every rule and refusal has a test | `rules.rs` and `proposals.rs`, one test per group, and the full table of links in `links_join_only_allowed_pairs` |
| Who may do what, for every op | `every_op_is_allowed_to_the_right_actors`, with and without a proposal |
| A new op needs a row and a record | That test's `match` has no catch-all, and `the_first_format_still_reads` compares the file with the list of ops. `every_stored_name_is_in_the_file` does it for every other name. |
| Private looks like missing | `a_private_item_looks_missing_to_others`, `a_problem_is_hidden_with_its_last_visible_card`, `what_is_hidden_is_not_given_away` |
| Undo names who, unless hidden | `undo.rs`: `it_stops_only_on_the_same_part`, `it_says_nothing_about_hidden_items` |
| A newer format is refused | `a_newer_format_is_refused_by_name` |
| TypeScript compiles and stays up to date | `tsc`, and `the_committed_board_types_are_up_to_date` in `crates/core/typescript.rs` |
| An AI never replaces what a person entered (added while building) | `entered.rs`, one case per field, and `an_ai_never_replaces_what_a_person_wrote` on random batches, which follows the texts without trusting the marks |
| Architecture test unchanged | `tests/architecture.rs` passes and isn't in the diff |

**What differs from the plan, all small**

| What | Why |
|---|---|
| `Propose` and `WriteParagraph` carry `base_seq` | Only the caller knows which board the author had read. For a paragraph `core` was to fill it in, but then a card that changed while someone was writing would never show. |
| `Propose` leaves nothing to undo | Nothing on the board changed. You take a suggestion back by denying it. Otherwise Ctrl+Z after your AI suggested something would undo that, not your last change. |
| Accepting a request to publish leaves nothing to undo either | The item stays public, so the request can't wait again. Its other changes can be undone. |
| `AddNode` can leave the level out, and `core` fills it in | "Notes start private" is then in one place |
| `Proposal.rewrites` | Without it, accepting an old proposal could bring back a paragraph someone removed |
| A proposal is tried out when it is written | One that nobody could ever accept is refused at once |
| A proposal about something that is gone can only be decided by its author | Nobody can tell any more whether that was private |
| An AI never replaces what a person entered, in any field, also by accepting. The card, the link's reason and the problem's name got marks for it. | Decided while building: the plan only named a time and a paragraph. One check on what an op replaced covers every op, in `entered.rs`. |
| It can't change or remove a card or problem a person checked, remove anything public or added by a person, or move a card that was placed, either | `product.md` says so: never overwrites, moves or deletes what a person confirmed or entered |
| `was_checked` on cards, links and problems, added after the merge | An AI could hide its own published link and then remove it. The board has to remember a check after an edit, a new measurement or an undo cleared it. |
| An AI with `approve` can't accept time left out, nor confirm, reopen or remove a card when that changes which results count | The addition says a person sets it, because a client reads those numbers |
| `Filled` has a value for algorithms | Otherwise a problem named by detection says an AI named it |
| A proposal can't change something and then publish it | Nobody can have checked it, so it could never be accepted |
| Undo stops on a problem that someone hid from you since | Changing it directly is refused too |
| An AI with `approve` can also say no | `mcp.md` gives `resolve_proposal` both answers |
| A paragraph can't rest on a private card | Everyone on the team reads it |
| `Amount` names its fields, `Part` boxes cards and links, `Role` is `CardRole` | JSON, size, and a name already taken |
| `proptest` without its default features | They put a crate in the lock file that made the architecture test fail |
| `MessageId` and `RequestId` | The types need them |

**Bug hunt.** Eight Haiku agents gave 40 findings, 14 of them different. Two Sonnet agents judged each one. Four were real: two about who decides on a proposal for a private card, time left out, and problems that hold only other people's private cards. One of the two found a fifth, removed paragraphs. All five are fixed, each with a test. One more, about what a person wrote, was a gap in the plan. It is decided and in the table above. The others are what the plan asks for.

**Review.** A fresh session read the whole diff and found 15 things. 13 are fixed and 2 are under [Noticed](#noticed-not-done). It then read the fixes twice more, which found 6 and 3 smaller ones: fixed, or noted there too.

**Random sequences.** 400 per property in every test run. 12,000 per property passed on the final code.

**Planted bugs.** The first run planted 433 in the rules: 99 didn't compile, 312 were caught by the named tests, and 22 were not. Tests were added for those that matter. After all the fixes it ran again on the lines changed since then only, because the computer was busy: 216 planted, 15 didn't compile, 198 were caught and 3 were not. A test was added for those 3, and it catches them.

## Noticed, not done

- An AI can add a note that the whole team sees, without asking. The plan only says that notes start private.
- An algorithm may give a new problem a place. It then counts as placed by a person. Detection in task 10 should leave it empty.
- `pipeline.md` says "internal by default, like everything else". Notes are the exception.
- `pipeline.md` lets Reconcile suggest "nodes to merge". No op merges two cards, only problems. Task 11 can suggest removing one and moving its links, or ask for an op.
- An AI with `approve` can accept moving a card to another problem when nobody placed it by hand. The board doesn't record who chose the problem.
