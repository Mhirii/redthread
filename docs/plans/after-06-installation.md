# After 6. Installation and dashboard

Status: draft

## Goal

Anyone with Docker can start Redthread with one command, and see how it behaves on a dashboard while developing. Nothing is published yet: the workflow is ready, but nobody makes a tag before Ahmed does.

## Overview

| # | Pull request | Waits for | Same time as |
|---|---|---|---|
| 1 | [Image](#1-image) | - | 3, 5, 6 |
| 2 | [Compose and README](#2-compose-and-readme) | 1 | 3, 5, 6 |
| 3 | [Licences file](#3-licences-file) | - | 1, 2, 5, 6 |
| 4 | [Smoke test and tag workflow](#4-smoke-test-and-tag-workflow) | 2 | 3, 5, 6 |
| 5 | [Histogram limits](#5-histogram-limits) | - | 1, 2, 3, 4 |
| 6 | [Local Grafana](#6-local-grafana) | 5 | 1, 2, 3, 4 |

All can be built beside tasks 5 and 9, with one rule: pull request 4 goes in before task 9 changes `scripts/replicas.mjs`. The licences file is made anew in every build, so packages that come later are in it by themselves.

It replaces section 4 of [plan 6](06-upload.md#4-installation-and-dashboard). Its decisions 7, 8 and 14 hold.

## In scope

### 1. Image

Touches `deploy/Dockerfile`, `.dockerignore`.

- **`.dockerignore`** leaves out `local-data/`, `.git`, `.dev`, `.env*`, `target`, `node_modules` and `web/dist`. No real file may ever reach a layer.
- **The build stage** starts from `rust:1-trixie`, and `rustup` installs the version in `rust-toolchain.toml` with the WASM target. It also has Node 26.7.0 and pnpm 12.31.0, because `web/scripts/physics.mjs` calls Cargo. It runs `pnpm build`, then `cargo build --release --locked`, and fails when `web/dist` is empty, since `rust-embed` accepts that silently.
- **The last stage** is `gcr.io/distroless/cc-debian13:nonroot` with the binary alone: certificates, a writable `/tmp`, no shell, not root. Both stages are Debian 13, or the binary could need a newer glibc than it finds.
- Every base image is pinned by digest.

Done when:

- [x] `docker build` works from a clean checkout, and the container's `--version` answers.
- [x] The process in the container isn't root.
- [x] A marker file in `local-data/` is in no stage of the image.
- [x] With an empty `web/dist` the build fails, and says why.

### 2. Compose and README

Touches `deploy/compose.yaml`, `deploy/.env.example`, `README.md`.

- **Compose:** Redthread in `all` mode, Postgres 18.7 and RustFS 1.1.0, pinned by digest like `deploy/dev/compose.yaml`. It names the published image and how to build it, so it works before anything is published.
  - `rustfs/rc` runs `mb --ignore-existing` for the bucket, and Redthread waits for it.
  - Postgres and RustFS sit on an internal network without published ports. Redthread is on that one and on a normal one, listens on `0.0.0.0` inside, and is published on `127.0.0.1` only, for the operator's proxy.
  - Port, subnet, gateway and the path of the settings file are variables with a default, so a second one can run on the same machine.
  - The normal network has a fixed subnet and gateway, and `TRUSTED_PROXIES` is that gateway by default. The setting takes exact addresses only, and the gateway is what Redthread sees of a proxy on the host.
  - It gets 45 seconds to stop, because finishing requests and jobs takes up to 30, and sending the last measurements comes after.
- **Settings:** Redthread reads the `.env` file, so every optional setting of `config.rs` works, another S3 service too.
  - Required, with `${NAME:?...}`: the Postgres password, both S3 keys, `JWT_KEY` and `PUBLIC_URL`. `.env.example` names them empty, with `openssl rand -hex 32` for the secrets, which is safe inside a URL.
- **`README.md`:** install, the first person with the commands on the server, HTTPS, a proxy in a container, `TEXT_FILE` with its mount, another S3 service, and updating.
  - Disk space: files being read lie on Docker's disk, up to 4 at once of up to 5 GB each.
  - Backup: Postgres first, then S3, then the settings file. Files that the database names are then always in the copy.

Done when:

- [x] Following only the README, on a machine with only Docker, ends at the first login on `http://localhost:8080`.
- [x] Each required line left out stops the start, and the message names it.
- [x] From outside Compose, neither RustFS nor Postgres answers on any port.
- [x] Behind a proxy on the host, Redthread sees the address of the person, not of the gateway.
- [x] Stopping and starting again keeps the login and the files.

### 3. Licences file

Touches `web/scripts/`, `web/vite.config.ts`, `web/src/vite-env.d.ts`, `web/src/ui/AboutPage.tsx`, `web/src/text/en.json`, `web/e2e/text.spec.mjs`, `crates/api/src/frontend.rs`, `scripts/licences.test.mjs`, `scripts/check.mjs`.

- One script of ours reads both sides, and adds no tool:
  - Rust: `cargo tree --locked -p redthread -e normal,no-proc-macro` for Linux on x86-64, with the folders from `cargo metadata`. Macros run while building, and don't ship.
  - npm: `pnpm licenses list --prod --json`, which gives the folder of each package, and `tailwindcss` by name: it's a development package, but its base styles ship.
  - From each folder it takes the licence and notice files. A package without any gets the standard text of its licence, from a small folder next to the script. If that text is missing too, the build fails and names the package and the licence.
- A Vite plugin puts the result into the build as one text file with a hash in its name, the way `physics.mjs` adds the WASM. It includes the typefaces.
- The About page links to it. `frontend.rs` learns to send `.txt` as plain text, or the browser downloads it.
- The test is `scripts/licences.test.mjs`. `check.mjs` lets the script tests wait until the npm packages are there. The new link comes before the one that leads back, so `text.spec.mjs` presses Tab once more there.

Done when:

- [x] A test compares the file with what `cargo tree` and `pnpm list --prod --depth Infinity` name, and fails when one is missing or has no text.
- [x] `proptest` and `vitest`, which are only for testing, aren't in it. `tailwindcss` is.
- [x] The link on the About page opens the text in the browser, by keyboard too, and the accessibility check finds nothing.

### 4. Smoke test and tag workflow

Touches `scripts/smoke.mjs`, `scripts/client.mjs` (new, taken out of `scripts/replicas.mjs`), `.github/workflows/tag.yml`.

- **`client.mjs`** gives one client per person with its own cookies. Task 9 needs two at once.
- **Smoke test,** `node scripts/smoke.mjs`: starts Compose with fresh passwords in a temporary settings file, empty volumes, and a name, port and subnet of its own. Creates a workspace and a person with the commands, logs in, uploads the JTL and JMX of `testgen`, and waits until both are read and the script results are there. Then it removes everything it made.
- **Tag workflow:** a second job after the existing one, with a time limit of its own, the only one allowed to write packages. It builds the image, runs the smoke test against it, and only then pushes it to GitHub's registry with the version of the tag. The package is private, like the repo.
- It isn't part of `just merge-check`. Building the image takes too long for every merge.

Done when:

- [x] The smoke test passes here from a clean checkout, also while another Redthread runs, and leaves no container, volume or network.
- [x] It fails when Redthread can't reach S3, and says at which step.
- [x] The workflow runs the same script, before the push. The first real tag proves the workflow itself.
- [x] `node scripts/replicas.mjs` still passes.

### 5. Histogram limits

Touches `bins/redthread/src/telemetry.rs`. A short one.

The defaults start at 5, so every request under 5 seconds falls into one bar. Durations get steps from 5 ms to 5 minutes, lines per second from 10,000 to 10 million.

Done when:

- [x] A test records 20 ms and 2 s, and they fall into different steps.

### 6. Local Grafana

Touches `deploy/dev/`, `scripts/dev/`, `justfile`.

- One container, `grafana/otel-lgtm` 0.44.0, in the development Compose file under a profile of its own, both ports on `127.0.0.1`: 17703 for the page, 17704 for what Redthread sends over gRPC.
- `just grafana` starts it, prints its address, and says to run `just dev-stop` and `just dev`, because a running environment keeps its settings. `just grafana-stop` stops it.
- When it runs, `just dev` writes its address into `.dev/env`, and the name of the worktree as `service.namespace` in `OTEL_RESOURCE_ATTRIBUTES`, with a new `service.instance.id` at each start. The dashboard has a choice of worktree. Otherwise it writes neither, and nothing is sent.
- One dashboard as a JSON file, loaded at start: requests, errors and duration per route, files waiting, time and outcome of jobs, lines per second, S3 calls and their duration. All of these are measured today.

Done when:

- [ ] After uploading a run in development, every panel shows data. The errors panel shows 0, and a line after a request that fails.
- [ ] A request of about 20 ms and one of about 2 s are shown as different durations.
- [ ] Two worktrees that send at the same time can be looked at one by one.
- [ ] A log line in Grafana leads to its trace, from the request to the end of the job.
- [x] Without `just grafana`, no Grafana container starts and `.dev/env` has no address for it.

## Out of scope

| Not here | Done in |
|---|---|
| Panels for DataFusion memory, live connections, MCP calls and accepted suggestions | The tasks that bring them: 10, 9, 11 |
| Backup and restore commands, Helm | v1 |
| Limit for parsing 2 GB in the tag workflow | The first tag, as `tag.yml` says |
| Making a tag, publishing anything | Ahmed |

## Tests

| Test | What it proves |
|---|---|
| Licences against the packages that ship, in `just check` | Nothing ships without its notice |
| `node scripts/smoke.mjs`, by hand and on a tag | Installation, commands, login and reading work together |
| Looking at the dashboard after an upload | Each panel asks for a metric that exists |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates). Pull request 4 changes `tag.yml`, which decision 7 of plan 6 approved. Pull request 3 changes the order in `scripts/check.mjs`, and takes no check away.

## Steps

The six pull requests. With one session, in the order of the [overview](#overview).

## Risks and assumptions

- **`rustfs/rc` is young** (0.1). It only creates a bucket. If it can't, `docker compose` says so, and the operator creates it by hand.
- **The image is built for the machine that builds it:** x86-64 in the workflow.
- **RustFS and its client are Apache-2.0 or MIT,** Postgres has its own permissive licence. All run from their own images.
- **Grafana is AGPL.** It is only for development, and we neither ship nor change it.

### Docs to fix

Each pull request changes only its own section of a file.

| Where | Fix | PR |
|---|---|---|
| `README.md` | It says that nothing runs yet | 2 |
| `architecture.md` | The bucket step, the fixed gateway, how the licences file is made and what is left out, the histogram limits | 2, 3, 5 |
| `development.md` | How to start and stop Grafana | 6 |
| `quality.md` | The smoke test can be run by hand | 4 |
| `tasks.md` | Status | The last one |
| `decisions.md` | Our own licences script, GitHub's registry, Grafana for development only | 3, 4, 6 |

## Decided for Ahmed

- **A script of ours instead of `cargo-about`,** which plan 6 named. The build already has everything the script needs, and compiling another tool in each image build takes minutes.
- **Redthread is only published on `127.0.0.1`.** It speaks plain HTTP, so a proxy with HTTPS has to stand in front of it.
- **No health check inside the image.** It has no shell, and `/healthz` and `/readyz` answer from outside.
- **RustFS starts even with another S3 service,** and stays empty. Leaving it out would need a second way to start.
- **The smoke test isn't in `just merge-check`,** because of the time it takes.

## Evidence

Run on 28 December 2026 in Docker on an ARM Mac, from a clean copy with a new builder and empty volumes. A box without a tick still has to be shown.

| Part | Shown | Still to run |
|---|---|---|
| 1 | `docker build --file deploy/Dockerfile --tag redthread:try .`, then `docker run --rm redthread:try --version` answers. The user is 65532. A marker file in `local-data/` is in neither stage. With an empty `web/dist` the build stops and says so. | - |
| 2 | The commands of the README in their order, with nothing but Docker: Compose, workspace, person, role. The page opens and the login works, both asked for with `curl`. Each of the five required lines left out stops the start and is named. Postgres and RustFS publish no port. Behind a proxy on the host, one person who fails too often is refused, and another one isn't. After `docker compose down` and `up`, the old login still sees its file. | - |
| 3 | `node --test scripts/licences.test.mjs`: 434 packages, none missing, each with a text. A small build with only this plugin gives a file with a hash in its name. `text.spec.mjs` passes in Chromium. | - |
| 4 | `node scripts/smoke.mjs` passes while another Redthread runs, and leaves nothing. With `S3_ENDPOINT=http://rustfs:1` it fails at "upload the results and the script". `tag.yml` runs the script before the push. `node scripts/replicas.mjs` passes. | - |
| 5 | `cargo test -p redthread --bin redthread a_short_and_a_long_request` passes: 20 ms and 2 s fall into different steps, and so do 60,000 and 600,000 lines per second | - |
| 6 | A unit test: the settings name Grafana and the worktree only while it runs. `docker compose config` only lists Grafana with its profile. `just dev` alone starts no Grafana container, and `.dev/env` has no line for it. | `just grafana`, `just dev-stop`, `just dev`, an upload, and a look at each panel. A second worktree. A log line to its trace. |

## Noticed, not done

- **The version stays 0.0.0.** `scripts/release.mjs` makes a tag but doesn't change `Cargo.toml`, so the About page of a release would show 0.0.0.
- **Montserrat** is used on exported slides, but the About page only lists the other two typefaces. The licences file has all three.
