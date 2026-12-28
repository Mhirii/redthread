# Product

What Redthread is, its principles, and what is in v0.

## What it is

A detective board for performance test results.

1. The engineer uploads a JTL, a JMX and any other files.
2. Algorithms parse them, work out how the script behaves (user actions, nesting, dependencies between requests), check SLAs, detect anomalies and build a first board.
3. The engineer and AI agents add evidence, hypotheses and links, and can add more data at any time.
4. **Reconcile** re-reads everything and proposes changes as a diff.
5. Confirmed causal chains become red threads. The report follows them.

The closest existing tool found is Heimr, an open source AI root cause tool for load tests. Its site mentions no board, no reading of the JMX and no campaigns, so those are what set Redthread apart. Task 5 includes trying it on a synthetic JTL.

Redthread is a standalone product. The main users are Ahmed's team at first, and it should be sellable to clients later. It is self-hosted first; SaaS comes later and must stay possible without driving the design.

## Principles

- **The core is deterministic.** Parsing, metrics, SLA checks and detection never depend on an LLM.
- **One interface.** The UI, the MCP server and the future built-in AI all go through the same service layer and the same operations.
- **Everything is doable through MCP.** The product must be fully usable with only an external agent such as Claude Code. What stays with a person, in the app: verifying an item and making it public, which an agent can prepare, undo and redo, logins and tokens, corrections of the script, and renaming or deleting a project.
- **Code first, AI for the gaps.** Do everything that can be done reliably in code. AI only gets the leftovers that are too tricky or flaky to do programmatically.
- **Guess, don't ask.** Make the best guess, mark it as a guess, and let the user correct it. Ask only when the answer changes the result.
- **AI proposes, humans decide.** AI never overwrites, moves or deletes something a human confirmed or entered. It can flag it. The few small things it may do without asking are in [domain.md](domain.md#what-an-ai-or-algorithm-may-do).
- **Raw rows never go to an LLM.** It gets summaries and query results.
- **Dead ends stay.** Ruled-out hypotheses remain on the board, greyed out.
- **Fancy, never in the way.** It should look and feel great, and nobody should get tired of it on the hundredth click.
- **Any number of replicas.** No replica holds anything the others need.
- **The report cites its evidence.** Anything unproven stays out of the report.

## Scope

### v0

- JTL (CSV or XML) and JMX upload, parsing, and a parse results view
- Script model from the JMX: user actions, nesting, variables, dependencies
- The full board UI: cards grouped in problems, three themes, red threads that hang, sway and draw themselves, typed links, suggestions as dashed cards, run filter
- SLA rules and SLA checks
- Incident detection, with related breaches grouped and cascade failures stacked under their origin
- Op log behind every board change, with undo and redo
- Visibility on every item: public, internal or private, enforced on the server
- Client and internal versions of the report
- MCP server covering everything above
- Markdown report
- Email and password login, with a page to see and revoke logged-in devices
- Create a workspace, project, campaign and run
- Banish and obliterate a project
- Metrics, traces and logs of Redthread itself, from the first endpoint

**If there is time, in this order:**

1. JMeter logs: `jmeter.log` and every `jmeter-server.log`
2. Generic metrics CSV upload
3. Screenshot upload as evidence
4. Zip export of the report with its files
5. History mode in the UI (the data is recorded either way)

**If time runs short, cut in this order:** sway physics (keep a static sag and the draw-in), conversations in the UI, the campaign-level report view, pattern matching on JSR223 scripts (they become gaps). Do not cut the op log, visibility, the synthetic tests, the MCP server or login.

UI that isn't wired yet in v0 should be hidden or visibly marked as a demo, never left showing fake results next to real ones.

### Later

| Stage | Items |
|---|---|
| v1 | Tempo/OTel and Grafana exports, Dynatrace, PowerPoint export with the team template, PDF made from the deck, built-in AI (OpenAI-compatible and Anthropic APIs), Helm chart, full role management, script version diffs and label mapping, clock correction between injectors, backup and restore from the command line |
| After v1 | Datadog, k6, live multiplayer, swappable client branding |
| Much later | SSO, SaaS |
