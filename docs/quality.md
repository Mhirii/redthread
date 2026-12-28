# Quality

Tests, gates, benchmarks, and the rules on real data.

## Tests

Build `testgen` alongside the parsers. It writes a matching JMX, JTL and metrics CSV.

- **Pool saturation:** latency climbs from a known time, and the pool metric saturates 20 s earlier
- **Error burst:** 5xx on one endpoint for 3 minutes
- **Login cascade:** login fails for some threads and the requests using its token return 401. Expect one symptom.
- **General outage:** everything fails at once. Expect no cascade.
- **Load only:** latency rises with users and nothing is broken
- **Clean run:** no incidents expected
- **Regression:** the same scenario as the baseline, with one transaction slower
- **Struggling injector:** one of several injectors runs out of memory and its response times climb. Expect an injector symptom, not an application one.

The scripts should be messy on purpose: variables in labels, long ugly names, duplicate names, both transaction controller modes, and a Groovy script that sets a variable.

Each scenario states the expected incidents and time windows. Ahmed reviews those by hand, because an AI that writes both the code and the expected result can repeat the same mistake in both.

Also:

- Property tests on the parsers and on `apply`
- Replaying the op log always gives the stored board
- Every old format of the op log still reads, from files that are never edited ([domain.md](domain.md#core-schema))
- Three real runs, kept outside the repo and run locally only
- Board tests in Playwright on Chromium. Firefox and WebKit come back for v0.
- Visual checks of every screen in every theme that is built: Casebook first, all three for v0. The checks below that name themes follow the same rule.
- Every pair in `contrast.json` meets its value, in every theme that is built
- An automatic accessibility check on every screen and theme finds nothing. Cards faded by search or selection are excluded.
- The board works without a mouse: move between cards, open, fan, connect, move, undo
- Text and cards don't overlap at any zoom, on the forty-incident board
- Arranging never moves a card a person placed
- Put a marker in open, ruled out and question cards, then find it in no report and no export
- The averages of each chart match the table next to it
- Undo then redo any sequence of ops gives back the same board (property test)
- After obliterating a project, search Postgres, S3 and the caches for its data and expect nothing
- A publish test: every route and MCP tool refuses to publish an unverified item, and refuses any publish or verification that comes from an agent, including one with the `approve` permission.
- A leak test: put a unique marker in hidden items, then read every API route, MCP tool, live update, export and client report as a viewer, and expect to find it nowhere. Repeat for private items as an admin.
- A multi-replica test: several servers and workers behind plain round-robin. Upload in parts, edit one board from two clients, stop a worker mid-job, and expect no lost, duplicated or out-of-order work.
- A performance test on the 200-card board, including that an idle board draws no frames

[Quality gates](#quality-gates) says which tests run when.

## Quality gates

GitHub runs a short, cheap check. The slow work runs locally, so CI fits in half of a free account's 2,000 monthly minutes, about 1,000 for this project.

| When | Where | What | Budget |
|---|---|---|---|
| After each Claude Code edit | Local hook | rustfmt, Oxfmt and Oxlint on changed files, clippy on the changed crate | Seconds. If clippy is too slow, run it at the end of each turn. |
| Commit | Local hook | rustfmt, Oxfmt, Oxlint, clippy on changed crates, secret scan | About 10 s |
| Before a push | Local, `just check` | The fast set below | A few minutes |
| Before opening a pull request | Local, `just check` and `node scripts/e2e.mjs` | The fast set below, and the browser tests in Chromium. GitHub runs neither the Rust tests nor the browser tests on a pull request. | About 10 minutes |
| Pull request | GitHub, Linux only | The PR set below | About 5 minutes with a warm cache |
| Before a merge | Local, `just merge-check` | The heavy set below | About 30 minutes |
| Merge to `main` | GitHub | The main set below | Two jobs of at most 15 minutes |
| Before a tag | Local, `just release` | The release set below | As long as it takes |
| Tag | GitHub | Build and publish, below | About 30 minutes |
| Daily | GitHub | cargo-deny and the npm audit, since advisories appear without any commit | About 1 minute |

**Fast set, local**

- Docker must be running: the Rust tests use the shared development Postgres, with a throwaway database per test. Worktrees take turns.
- rustfmt and Oxfmt in check mode, Oxlint with type-aware rules
- A lint rule that refuses hex colours and arbitrary sizes in components
- clippy on the whole workspace, all targets, warnings denied, `unwrap` denied outside tests
- All Rust tests with nextest: units, proptest, insta snapshots, and every synthetic scenario
- Each crate has one test program for the tests inside its code, and one for those in its `tests/` folder. A new file there needs a line in the `main.rs` beside it, or its tests never run. nextest starts a process for every test, so none sees what another leaves behind.
- Uploads use an S3 in memory. The storage tests in the heavy set use real ones.
- The auth test and the leak test
- `tsc` strict and Vitest. The size of the front end is printed, and never fails
- Generated TypeScript types match the Rust ones
- Migrations never lose data. One test compares them with `origin/main`: those already there can't change, and new ones need a higher number. Another runs them one by one on tables with rows, and every row must still be there after each, with the same values. Only a column that the migration drops may be missing. A new table needs sample rows in `tests/filled/`, or the test fails.

**PR set, GitHub**

- rustfmt and clippy
- `tsc`
- cargo-deny and the npm equivalent: allowed licences only, no known advisories
- Secret scan with gitleaks

A new push cancels the run still going for the same pull request. Changes to docs only skip it. It reads the Rust cache that `main` saves, and saves none.

**Main set, GitHub**

- clippy, and all Rust tests, including the auth test and the leak test
- The first job builds and saves the Rust cache, also for pull requests. The second one runs the tests.
- Each prints the free disk space at the end.

Changes to docs only skip it.

**Heavy set, local**

- Playwright on Chromium, in every theme that is built
- The multi-replica test
- The storage tests against both S3 implementations, RustFS and SeaweedFS (`node scripts/storage.mjs`)
- Two servers behind round-robin and two workers, one killed while it reads and one while it analyzes, and two people on one board while one server stops (`node scripts/replicas.mjs`)
- The idle board test

`just merge-check` posts its result on the pull request, tied to the exact commit. A newer commit makes the result out of date.

**Release set, local**

- Everything above
- The fps targets on a real old laptop
- Real Safari on a Mac, when one is available

`just release` runs these, asks for the two manual checks, and only then creates the tag, with the results in the tag message. The tag workflow refuses a tag without them.

**Tag set, GitHub**

- Full release build
- The 2 GB JTL parsing limit
- Container image, built and published
- Smoke test: start Compose, log in, upload a run. The image is only published when it passes. By hand: `node scripts/smoke.mjs`, which builds the image first and removes everything it made.

**Benchmarks**

Not part of a check before v0. `node scripts/benchmark.mjs` prints the table.

- Always compare like with like: the same JTL, the same operations, on `main` and on the branch, on the same machine, one after the other. The JTL is generated once with a fixed seed and never changes.
- A new feature gets its own benchmark. It doesn't count against the existing ones.
- Opening a board of 200 cards is timed from the request to the first event, on a real server with a database of its own.
- **Slower is a warning, not a failure.** If the cost is expected, merge.
- **One hard limit:** the time to parse a 2 GB JTL. It runs on the tag workflow. Set it to twice the first time measured there, once the parser works.
- Frame rate can't be measured in CI, because the machines have no GPU. Check the fps targets in [frontend.md](frontend.md) by hand on an old laptop before each release. An idle board drawing nothing is a normal test, and it can fail.

`cargo-mutants` runs locally about once a week on `core`, `script` and `analysis`. It plants small bugs and lists the ones no test caught. It reports and doesn't block.

**Rules**

- `main` is protected. Changes arrive through a pull request with the PR set green and a passing `just merge-check` on the latest commit. No direct pushes, for humans or agents. The one exception is the initial commit, which gives worktrees and pull requests a base. If GitHub's branch protection isn't available on the current plan, a local pre-push hook blocks pushes to `main`.
- **Only synthetic data in the repo, the tests, CI logs and artifacts.** Never a real JTL, JMX, log, screenshot, hostname or company name. Real data is used only in tasks 3, 5 and 13, locally, from `local-data/`, which git ignores. In task 3, only our own parser reads it, and it prints only counts: no label, URL, host or file name.
- **Potentially sensitive files stay on Ahmed's machine.** That includes AI: whatever Claude Code reads is sent to a cloud model, so it never opens the raw JTL, JMX and log files in `local-data/`; its settings deny them. It may run the counting tool from task 3 and `redthread analyze` on them and read the output, and read the existing report that Ahmed puts next to them. Labels and findings from those tests do reach the model that way, which Ahmed accepts.
- If Claude Code needs the raw data to debug, first run `redthread anonymize`, built in task 5. It keeps timings, statuses, order and structure, and replaces labels, URLs, hosts, thread names, variables, messages and scripts with made-up ones. The result is easier to share with an agent, but it still never goes into the repo.
- When a check fails, fix the code, or stop and tell Ahmed.
- Claude Code never changes expected values, snapshots, lint settings or CI files to make something pass, never skips or deletes a test, and never uses `--no-verify`.
- CI lists any change to those files at the top of the pull request, so the review sees it.
- Every `#[allow]` or lint exception carries a written reason; clippy checks this.
- A flaky test is a bug. Fix it or remove it with Ahmed's approval; don't retry until it passes.
- `design/` is reference material, so no formatter, linter or unused-code check covers it. The secret scan does.

**Claude Code setup:** install the official rust-analyzer plugin, so it works with real type information and compiler errors.
