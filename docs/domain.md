# Domain model

Campaigns, runs, nodes, links, visibility, undo, deletion, and the core schema.

```
Workspace
  Project
    Campaign            one board each
      Run               baseline | load | stress | scalability | other
        Source files    one JMX, one or more JTLs, JMeter logs, metrics CSV, traces, screenshots
```

- A campaign groups the runs behind one report, for example a week with baseline, two average load tests, stress and scalability.
- A single-run investigation is a campaign with one run. There is no special case.
- The board has a run filter. Selecting one run fades out the others.
- The baseline is the reference for comparing the other runs.
- **Each run keeps its own JMX**, because scripts change during a campaign. Identical files are stored once. If two runs being compared have different JMX files, the comparison says so. In v1, the difference becomes a Change card, and renamed labels can be mapped to each other.
- **A run can hold several JTLs and logs**, for distributed tests. Each file records which injector it came from and a clock offset, zero by default. Measuring and correcting the offset waits for v1.
- Roles are view, edit and admin, granted on a workspace or a project. v0 stores the role and checks it in the service layer; the management UI can wait.
- Every table holding workspace data carries `workspace_id`, so a workspace can become a tenant later.

## Visibility

Every node, link, conversation and file has one of three levels:

| Level | Who sees it |
|---|---|
| Public | Everyone with view access or above |
| Internal | Editors and admins |
| Private | Only the person who added it, and AI acting for them. Not even admins see it in the app. |

The app says "Client" where the docs and the code say "public". It is the same level.

- **New items start as internal**, including symptoms the algorithms put on the board. Notes are the exception: they start private. Nothing reaches a viewer until an editor makes it public (see Making something public).
- Clients only ever get the view role.
- Only the owner can change a private item. Editors can switch the rest between public and internal.
- A link is never more visible than the two nodes it joins, and a file never more than the item it belongs to.

**Making something public**

An item becomes public only when both are true, and the server refuses otherwise:

1. **It is verified.** A person checked it and marked it so; the item records who and when. Hypotheses and root causes must also be confirmed. A link counts as verified once a person accepted it.
2. **An engineer chose to publish it.** Never an algorithm, an AI or a default. No token permission changes this, not even `approve`.

If the content of a public item changes, a person has to verify the change before viewers see it. Until then they keep seeing the last verified version.

Everyone above viewer is told this rule where it matters: a short line next to the visibility switch, and in the publish dialog. The dialog shows what the client will see, including links and red threads that become visible with it, and warns that something already seen can't be taken back. Several items can be published in one go, with one dialog.

**When an AI wants something public,** it can only ask. The request is direct, with no filler, and has four parts:

- **What:** the exact item and what the client will read
- **Why:** the reason to show it, in one or two sentences
- **Impact:** what it means for us, stated plainly, including who will look responsible
- **If it stays hidden:** what the client report will miss or get wrong

Example:

> **Publish "Injector 3 ran out of heap at 14:31"?**
> **Why:** it explains the 14:31 spike. Without it, the spike looks like an application problem.
> **Impact:** your team will look responsible for an invalid test window, and the client may ask for a rerun at your cost.
> **If it stays hidden:** the report can't use the results from 14:28 to 14:40, and must not blame the application for them.

The AI gives this in the chat and files it as a request. The engineer publishes with one click in Redthread. A "yes" typed in the chat isn't enough, because the server can't tell it from the agent saying so. If the engineer says no, the AI doesn't ask again unless new evidence changes the case.

**Hidden means never sent.** The server filters in the service layer, so the UI, the API, MCP, live updates, exports and file downloads all follow the same rule. Hiding something in the browser doesn't count. That includes the indirect ways to notice it:

- Counts on evidence stacks, on problems and in "For you" only count what that person can see.
- History and live updates skip hidden changes. Viewers get their own position numbers, so there are no gaps to notice.
- A viewer asking for a hidden item gets the same "not found" as for one that never existed.
- Red threads are drawn per person from the items they can see. If a step is hidden, the thread runs between the visible ones.
- Viewers get no raw files, SQL or run-wide data, only what is on public cards. Otherwise they could find a hidden problem in the data itself.

## Undo and redo

- Ctrl+Z and Ctrl+Shift+Z, plus buttons. It covers every board change: moves, edits, links, statuses, accepting and denying.
- Undo adds a new op that reverses the old one. History is never erased, so undo shows in it too.
- You undo your own changes only, including what your AI did for you. A batch accepted together is undone together.
- If someone changed the same item since, undo stops and says who changed what, instead of overwriting them.
- Making something public is not undoable this way, because someone may have read it. Ctrl+Z skips it, and the item has to be made internal on purpose.

## Deleting a project

- **Banish:** the project disappears for everyone and can be brought back for 30 days, set in config. Then it is obliterated.
- **Obliterate:** gone at once and for good. Admins only, after typing the project's name.
- Obliterating removes rows, op log, conversations, files and old file versions in S3, Parquet, local caches and queued jobs. A job verifies that nothing is left and reports it.
- What stays is one line with the project's ID, who did it and when. No name and no content.
- Backups made earlier still hold the data until they expire, and the dialog says so. After a restore, the list of obliterated IDs is applied again, so a dead project doesn't come back.

**The words**

Humour is welcome here, with one rule: the dialog states the facts plainly first, and the joke comes after. Nothing funny when something fails.

*Banish*

> **Banish "Checkout Q3"?**
> It disappears for everyone. You have 30 days to bring it back.
> [Banish it] [Let it stay]

- Done: "Checkout Q3" has been banished. It's somewhere cold, thinking about what it did.
- Brought back: "Checkout Q3" is back from exile. It doesn't want to talk about it.
- After 30 days: Nobody came back for "Checkout Q3". It has faded into oblivion.

*Obliterate*

> **Obliterate "Checkout Q3"?**
> This permanently deletes 12 runs, 214 cards and 8.3 GB of files. It can't be undone. Backups keep a copy until 3 March.
> Type the project's name to confirm.
> [Obliterate it] [Spare it]

Done, one at random:

- "Checkout Q3" has been obliterated to oblivion. Oblivion left no forwarding address.
- "Checkout Q3"? Never heard of it.
- "Checkout Q3" has been obliterated. No body, no case.
- The evidence is ash. The witnesses are ash. "Checkout Q3" is ash.

The name appears only in this message, on the admin's screen. It is not stored.

If the deletion fails: "Not everything could be deleted. The project stays hidden and we will try again. Details: ..."

## Node types (fixed)

| Type | Meaning | Runs | Colour and icon |
|---|---|---|---|
| Symptom | Something observed: SLA breach, spike, error burst | Exactly one | Orange, a pulse |
| Evidence | Chart, metric, trace, screenshot, log | Exactly one | No card of its own, see below |
| Hypothesis | Possible explanation | One or more | Purple, a light bulb |
| Root cause | The confirmed origin | One or more | Red, a pin |
| Recommendation | What to fix | Any | Green, a check |
| Change | Something changed between runs, e.g. "pool raised to 50" | Between runs | Teal, two arrows |
| Open question | Something only a person or an agent can answer, or missing evidence to fetch. A dashed card on the board ([script-model.md](script-model.md#asking-the-user)) | Any | Yellow, a question mark |
| Note | Anything else | Any | Grey, lines of text |

Hypothesis status: `open`, `confirmed`, `ruled_out`.

**Evidence** is a node in the data. On the board it is a file, stacked under each card it is linked to. The app draws it from a short spec, which names the file and the lines, columns or time range to read. The app reads the values itself, so a drawing can't show something the file doesn't say. A screenshot is shown as it is.

## Link types (fixed)

| Type | From | To |
|---|---|---|
| supports | evidence | symptom, hypothesis, root cause |
| contradicts | evidence | hypothesis, root cause |
| causes | hypothesis, root cause | symptom, hypothesis |
| fixes | recommendation | root cause |
| answers | evidence | open question (closes it) |
| recurs | symptom | symptom in another run |
| affects | change | symptom, evidence, hypothesis |

Validate these pairs in `core`. Always store `causes` as cause to effect, and reject cycles.

## Red thread

A red thread is a path of accepted `causes` links from a root cause to a symptom, where every hypothesis and root cause on the path is confirmed.

Example: missing index → pool exhausted → slow checkout.

It is computed from the board, never stored as its own object, so it cannot go stale.

## Problems

A problem is a named group of cards about one thing that went wrong.

- Every card is in exactly one problem. Evidence isn't a card, so it follows the cards it is linked to.
- Creating, renaming, moving and merging problems are ops like any other. A new incident starts a problem or joins an existing one.
- **Position:** a card's place is relative to its problem, and optional. Empty means the board arranges it, set means a person placed it. Arranging therefore writes nothing to the op log, and never moves a card that someone placed.

The board also records more than the schema below shows:

- what an AI filled in, per field, until a person confirms or changes it
- on evidence, whether it speaks for a card, against it, or neither
- on a recommendation, whether it is open, done or worked, the effort, and the values before and after
- on a question, the answer, who gave it, and the answer an AI suggests

A report paragraph records its text, the cards it rests on, the version of the board it was written from, and whether a person edited it.

Task 7 settles the types.

## Time

- Every symptom and evidence node belongs to one run and has a time window.
- A screenshot's time can come from, in order: a human, the card it was dropped on, the file name, or AI reading the image. It can also stay empty.
- A node without a time stays on the board with a small "no time" tag, and correlation treats it as weaker.
- AI can fill an empty time or flag a wrong one. It never overwrites a time set by a human.

## Core schema

A starting sketch for the `core` crate. `Timestamp` comes from `jiff`. IDs are 128 bits, written the way UUIDs are, with a small type of our own in `core`: the `uuid` crate declares dependencies that do I/O. Add the derives.

```rust
pub struct NodeId(pub u128);
pub struct LinkId(pub u128);
pub struct RunId(pub u128);
pub struct CampaignId(pub u128);
pub struct UserId(pub u128);
pub struct FileId(pub u128);
pub struct ProposalId(pub u128);

pub struct Millis(pub u64);
pub struct Ratio(pub f64); // 0.0..=1.0, never a percentage

pub struct TimeWindow {
    pub start: Timestamp,
    pub end: Timestamp,
}

pub enum TimeSource { Data, Human, InheritedFromCard, FileName, Ai }

pub struct ObservedTime {
    pub window: TimeWindow,
    pub source: TimeSource,
}

pub enum HypothesisStatus { Open, Confirmed, RuledOut { reason: String } }

pub enum NodeKind {
    Symptom { run: RunId, time: Option<ObservedTime>, consequences: Vec<Consequence> },
    Evidence { run: RunId, time: Option<ObservedTime>, content: EvidenceContent },
    Hypothesis { runs: Vec<RunId>, status: HypothesisStatus },
    RootCause { runs: Vec<RunId>, confirmed: bool },
    Recommendation,
    Change { after: Option<RunId>, before: Option<RunId> },
    OpenQuestion { closed: bool, impact: f32 }, // sorts the question tray
    Note,
}

pub enum EvidenceContent {
    File(FileId),
    Query { sql: String }, // re-runnable, drawn as a chart or table
    Text(String),
}

pub enum Visibility { Public, Internal, Private { owner: UserId } }

pub struct Verification { pub by: UserId, pub at: Timestamp } // always a person

pub struct Node {
    pub id: NodeId,
    pub visibility: Visibility, // Internal by default
    pub verified: Option<Verification>, // required before Public
    pub kind: NodeKind,
    pub title: String,
    pub body: String, // Markdown
    pub position: (f32, f32),
}

/// Failures explained by this symptom, stacked under its card.
pub struct Consequence {
    pub element: ElementId,
    pub failed_samples: u64,
    pub via: Vec<DependencyId>,
}

pub enum LinkKind { Supports, Contradicts, Causes, Fixes, Answers, Recurs, Affects }

pub struct Link {
    pub id: LinkId,
    pub visibility: Visibility, // capped by the two nodes
    pub kind: LinkKind,
    pub from: NodeId,
    pub to: NodeId,
    pub rationale: String,
}

pub enum ActorKind {
    Human,
    Agent { name: String },
    Algorithm { name: String, version: String },
}

/// "Ahmed" is Human + on_behalf_of Ahmed.
/// "Claude, for Ahmed" is Agent + on_behalf_of Ahmed.
pub struct Actor {
    pub kind: ActorKind,
    pub on_behalf_of: Option<UserId>, // None only for algorithms
}

pub enum Op {
    AddNode(Node),
    EditNode { id: NodeId, title: Option<String>, body: Option<String> },
    MoveNode { id: NodeId, position: (f32, f32) },
    SetNodeKind { id: NodeId, kind: NodeKind }, // status, time, promotion
    RemoveNode { id: NodeId },
    VerifyNode { id: NodeId },
    SetNodeVisibility { id: NodeId, visibility: Visibility },
    SetLinkVisibility { id: LinkId, visibility: Visibility },
    AddLink(Link),
    RemoveLink { id: LinkId },
}

/// Append-only history. The board is the result of replaying it.
pub struct OpRecord {
    pub seq: u64, // per campaign, strictly increasing
    pub campaign: CampaignId,
    pub at: Timestamp,
    pub actor: Actor,
    pub from_proposal: Option<ProposalId>,
    pub op: Op,
}

pub enum ProposalStatus { Pending, Accepted, Denied, Stale }

/// Suggested by an algorithm or an AI. Not on the board until accepted.
pub struct Proposal {
    pub id: ProposalId,
    pub campaign: CampaignId,
    pub actor: Actor,
    pub base_seq: u64,
    pub op: Op,
    pub reason: String,
    pub publish_case: Option<PublishCase>, // required when the op makes something public
    pub status: ProposalStatus,
}

pub struct PublishCase {
    pub impact: String,
    pub if_hidden: String,
}

pub enum Target { Node(NodeId), Link(LinkId), Proposal(ProposalId) }

pub struct Message {
    pub target: Target,
    pub actor: Actor,
    pub at: Timestamp,
    pub body: String,
}

pub enum RequestKind { Ask, Reverify, Reconcile }
pub enum RequestStatus { Queued, Claimed, Done, Failed }

/// What the JMX says will happen. Belongs to one JMX file, not to a run.
pub struct ElementId(pub u128);
pub struct DependencyId(pub u128);

pub enum ElementKind { ThreadGroup, Transaction { parent_sample: bool }, Controller, Sampler }

pub struct ScriptElement {
    pub id: ElementId,
    pub parent: Option<ElementId>,
    pub kind: ElementKind,
    pub name: String, // as written, e.g. "Get product ${id}"
    pub enabled: bool,
    pub is_user_action: bool,
}

/// How we know something. Anything but Static and Human is shown as a guess
/// until the JTL check or a human confirms it.
pub enum Provenance { Static, Pattern, Ai { agent: String }, Human }

pub enum JtlCheck { NotTested, Consistent, Contradicted }

/// `to` reads a variable that `from` sets.
pub struct Dependency {
    pub id: DependencyId,
    pub from: ElementId,
    pub to: ElementId,
    pub variable: String,
    pub provenance: Provenance,
    pub jtl_check: JtlCheck,
}

/// Something code could not work out, e.g. what a Groovy script sets.
pub struct ScriptGap {
    pub element: ElementId,
    pub content_hash: String, // cache key for the answer
    pub excerpt: String,      // secrets already scrubbed
}

/// Work waiting for an AI. An MCP client or the built-in AI picks it up.
pub struct AgentRequest {
    pub kind: RequestKind,
    pub target: Option<Target>, // None means the whole board
    pub prompt: String,
    pub requested_by: UserId,
    pub status: RequestStatus,
}
```

**Rules**

- `apply(board, op) -> Result<Board, OpError>` is a pure function in `core`. All validation lives there.
- `visible_to(board, viewer) -> Board` is also a pure function in `core`. Every read goes through it.
- `VerifyNode`, and any op that makes something public, are refused unless the actor is a person signed in to the app. MCP tokens can't do either.
- Proposals and messages take the visibility of what they are about.
- Pending proposals stay proposals in the data. The board only draws them, as dashed cards.
- Algorithms may add symptoms directly, since those are measurements. Everything else from an algorithm or an AI is a proposal.
- Accepting a proposal writes an op with the accepting human as actor and `from_proposal` set, so history shows both.
- A proposal whose target changed since `base_seq` becomes `Stale` and has to be proposed again.
- Store the current board as a projection next to the op log, so loading never replays everything.
