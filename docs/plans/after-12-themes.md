# After 12. Clean and Detective, and the theme picker

Status: approved

## Goal

Each person picks Casebook, Clean or Detective, and every page that exists looks right in it. [STYLE.md](../../design/STYLE.md) says what the themes are, and `design/reference.html` shows every component in all three.

## What is there

- `web/src/theme/theme.css` has all token names and Casebook's values. The values of the other two are finished in [design/theme.css](../../design/theme.css), with every pair of colours measured in [CONTRAST.md](../../design/CONTRAST.md).
- Components use only tokens, so pages outside the board mostly follow by themselves. What goes beyond tokens is in the rules `[data-theme=…]` of `design/components.css`: cards, stacks, files, seal, stamp and the background of the board.
- **Not there:** the four typefaces of Detective in `web/`, use of `font-card`, `font-typed` and `font-hand`, any place to pick or keep a theme (`data-theme` is written into `index.html`).

## The parts

Each is one pull request, one after the other, because all of them change `theme.css` or `board.css`.

| # | Part | Afterwards, a performance engineer can |
|---|---|---|
| 1 | [Clean and the picker](#1-clean-and-the-picker) | Pick Casebook or Clean, and find it again on another computer |
| 2 | [Detective's pages](#2-detectives-pages) | Nothing new yet: every page but the board is right in Detective |
| 3 | [Detective's cards](#3-detectives-cards) | Nothing new yet: the board is brown, and each kind of card is its own piece of paper |
| 4 | [Detective's files and thread](#4-detectives-files-and-thread) | Pick Detective |

## In scope

### 1. Clean and the picker

**In:** Clean's values, a flat board, no seal, straight stacks, and the red thread as a plain curve without pins, which is a new drawing: low effects shows pins. A box "Theme" on the sessions page, with a small picture of each finished theme. The server keeps the choice per person, and the app asks for it after the login. The browser remembers the last one, so the loading and login pages and the demo have it too, and tests set it there. The contrast test reads each theme by itself: today it would only see the last one in the file. **Out:** a settings page, and following the system's light or dark. **Files:** a migration (`users.theme`), `crates/storage/`, `crates/service/`, `crates/api/` (`/api/me` and a new `PUT /api/me/theme`), `tests/`; in `web/src/`: `theme/`, a new `state/theme.ts`, `start.ts`, `main.tsx`, `routes/login.tsx`, `api/`, a new `ui/ThemeBox.tsx`, `ui/SessionsPage.tsx`, `board/` (`wires.ts`, `paths.ts`, `useWires.ts`), `en.json`; `scripts/contrast.test.mjs`, a switch in `web/gallery/main.tsx`, a new `web/e2e/themes.spec.mjs`. **Done when:**

- [x] The contrast test passes for Casebook and Clean, and names the theme of a pair that is too weak.
- [x] Picking Clean changes the page at once, and the same person has it after logging in from another browser (`themes.spec.mjs`).
- [x] After a reload, the loading screen is in Clean already (`themes.spec.mjs`).
- [x] The demo board in Clean shows no dots, pins, seals or canvas, and its red thread is a plain curve (`themes.spec.mjs`).
- [x] The accessibility check finds nothing in Clean on the page of all components and on the sessions page (`themes.spec.mjs`).

### 2. Detective's pages

**In:** Detective's values and its four typefaces, loaded only in Detective, with their licences on the About page. Boxes, dialogs, menus and charts are light paper, and what stands beside them is light on brown. **Out:** the board, the slides of the export (they never follow a theme), and Detective in the picker. **Files:** `web/src/theme/` (`theme.css`, `base.css`, `panel.css`, `report.css`, `fonts/`), `web/src/ui/AboutPage.tsx`, single components in `web/src/ui/` and `web/src/report/` that assume a dark page, `web/gallery/main.tsx`, `scripts/contrast.test.mjs`, `web/e2e/themes.spec.mjs`. **Done when:**

- [x] The contrast test passes for all three themes.
- [x] The accessibility check finds nothing in Detective on the pages login, projects, project, campaign, run, script, sessions, About, report and all components (`themes.spec.mjs`).
- [x] A visit in Casebook loads none of Detective's typefaces (`themes.spec.mjs`).
- [ ] A screenshot of each of these pages is in the pull request, and none shows a dark box left over from Casebook.

### 3. Detective's cards

**In:** the brown gradient, dashed frames around problems, the seven kinds of cards in all their states, the stamp "Ruled out", and the coloured blocks when zoomed out. The rules of `design/components.css` are written anew, because names and sizes differ in `web/`. **Out:** tilted cards, and files. **Files:** `web/src/theme/board.css`, `web/src/board/Card.tsx`, `en.json`, `web/gallery/board.tsx`, `web/e2e/themes.spec.mjs`. **Done when:**

- [x] In a screenshot beside `reference.html`, each kind has the paper, typeface and mark of its design: double line (symptom), ruled lines (hypothesis), red frame and seal (confirmed cause), plain paper (recommendation), cut corners (change), handwriting (question and note).
- [x] A ruled out card has the stamp and no line through its title (`themes.spec.mjs`).
- [x] No text runs out of its card on the demo board of forty incidents (`themes.spec.mjs`).
- [x] The accessibility check finds nothing on that board, near and zoomed out (`themes.spec.mjs`).

### 4. Detective's files and thread

**In:** stacks, fanned files and evidence in the panel as paper with the name below the picture, the red thread between brass pins, and Detective in the picker. **Out:** new drawings. **Files:** `web/src/theme/` (`board.css`, `panel.css`), `web/src/board/` (`EvidenceFile.tsx`, `Fan.tsx`, `hanging.ts`), `web/src/ui/ThemeBox.tsx`, `web/gallery/panel.tsx`, `web/e2e/themes.spec.mjs`. **Done when:**

- [x] In a screenshot beside `reference.html`, a stack, a fanned file and a short file have the paper and typeface of their design.
- [x] The red thread hangs between brass pins, also in low effects (screenshots of both).
- [x] Picking Detective on the sessions page and opening the demo board shows it in Detective (`themes.spec.mjs`).

## Decided for Ahmed

- **The picker is on the sessions page,** because there is no page for settings, and it lists only finished themes.
- **Cards aren't tilted in Detective.** The design turns each by up to 1°. That blurs text while zooming, and moves the pins off the edge.
- **The words stay the same.** The prototype says "plate" for a file in two themes. STYLE.md is newer and forbids it.
- **Not every browser test runs three times.** All run in Casebook. `themes.spec.mjs` covers the other two.

## Checks

`just check` and the browser tests in Chromium run on the Mac before each pull request is opened. The rest runs once, after the last part.

## Docs to fix

`frontend.md` (all three are built, where the picker is, no tilt), `quality.md` (which tests run in each theme), `tasks.md` (status).
