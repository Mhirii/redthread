# Front end

Theme, motion, board, performance, and the locked tooling.

Desktop only, in current Chrome, Edge, Firefox and Safari. English only, for the app and the reports, with French possible later through the text files.

## Text

- All text lives in text files, none in the code: UI, dialogs, jokes, notifications, errors, emails later, and the report's fixed sentences.
- An operator can change any of it with their own file, which holds only the lines they want to replace. No rebuild, no editor in the UI.
- Two tones ship with it: **Detective**, the default, and **Plain**, with no jokes and neutral labels. The tone is a setting per workspace.
- A replaced line must keep its placeholders, such as the project name or the number of runs. The server checks the file at start, reports bad lines and uses the original for those.
- Some lines can be reworded but not emptied: what a deletion removes, what a publish shows to the client, and errors.
- MCP tool names, statuses and op names are not text and never change.

## Theme

The detective theme covers the whole app, not just the board:

| Screen | Look |
|---|---|
| Login | Office door or badge check |
| Workspaces and projects | Filing cabinet with drawers |
| Campaign | Case folder, with one tab per run |
| Upload | Dropping documents into the folder |
| Parse results | Typed case sheet with the script tree |
| Report preview | Typed report in the folder |
| Settings and sessions | Index cards; revoking a session stamps it "revoked" |

These looks are a starting point to judge on screen. The rule is that the theme is in the surface and never in the way: tables, forms, numbers and errors stay in a plain readable font, buttons look like buttons, and contrast meets WCAG AA. Handwriting fonts are for titles and short labels only.

## Light and dark

- **Light:** the cork board by day.
- **Dark:** the same board at night, on a dark wooden desk under a warm lamp. Paper is dimmed but stays paper, and the red threads stand out more.
- Follows the system setting by default, with a switch to override it, saved per user.
- One set of components with colour tokens. No colour is written directly in a component, and the PixiJS canvas reads the same tokens.
- Charts, status colours and contrast are checked in both modes.
- Exported reports always use the light version.

## Motion

An animation gets the time its reason deserves. The more often something happens, the faster it is.

| Moment | Examples | Duration |
|---|---|---|
| Constant | Open a card, click, hover, switch tabs | 0.1 to 0.2 s |
| Occasional | Tags fluttering out, accept stamp, fanning out evidence | 0.25 to 0.5 s |
| Milestone | Chain confirmed, investigation finished, report ready | 1 to 2.5 s, as fancy as it deserves |

- Animations never block input. The action happens at once and the animation follows it.
- Any click or key skips a milestone animation, and it never replays by itself.
- Thread sway isn't on a timer; it settles by itself while the user keeps working.
- Durations live in one file as named tokens, so the feel can be tuned in one place.
- Judge it after an hour of real use, not on first sight. If something gets annoying, shorten it or remove it.

## Around the board

Run filter, question tray with its counter, history mode switch, reconcile button. Nothing else.

## How the board is drawn

From back to front:

1. **Cork and shadows:** a repeating image and pre-made shadow images. Nothing to compute.
2. **Cards:** React Flow nodes, normal HTML, so text stays sharp and editable.
3. **Threads and links:** one transparent PixiJS canvas that follows the board's camera. Threads run over the cards from pin to pin.

- The canvas ignores the mouse. Clicks on links go to invisible, wider React Flow edges beneath.
- Pins sit at the top edge of cards, and threads avoid crossing a card's text where they can.
- Thread physics and drawing run outside React's render loop.

## Performance

It must be usable on an old office laptop.

- **Draw nothing unless something moves.** An idle board runs no animation loop.
- A thread's simulation sleeps once it settles. Only threads on screen are simulated.
- Cards off screen are not rendered (`onlyRenderVisibleElements`).
- Zoomed out, cards become simple shapes with a title.
- Charts receive small, pre-aggregated series from the server, never raw samples.
- **Low-effects mode:** plain curves instead of physics, no shadows or flutter. It uses SVG, so it also covers machines without WebGL. It switches on when frames are slow or the system asks for reduced motion, and there is a manual switch in settings. Every feature still works.

Targets, on a board with 200 cards and 50 threads:

- Idle: no frames drawn
- Dragging and panning: 60 fps on a normal laptop, at least 30 fps in low-effects mode with the CPU throttled 4x

## Board

**Look**

- Cork background, push pins, slightly tilted paper
- Threads tied to the push pins, over the cards
- Text stays crisp and straight enough to read
- Zoomed out: title and status colour only. Zoomed in: the full card.

**Keeping it readable**

- Only red threads show by default.
- Hover or select a node to see its own links.
- Evidence stacks under the card it supports, with a count. Click to fan it out.
- Suggested links are faint and dashed. In the default view, show a count on the node and the dashed lines on hover.
- Ruled-out hypotheses are grey.
- Consequences of a failure are stacked under the failure that caused them, with a count.
- Guessed links have their own line style, different from confirmed and suggested ones.
- Questions stay in the tray. The board shows only the counter.

**Clicking a suggested link** never accepts it. Paper tags flutter out from that spot:

- Accept: a red rubber stamp
- Deny: crossed out with a marker
- Ask a question
- Re-verify with AI
- Start a conversation: a notepad page clipped to the line

Without a built-in AI, Ask and Re-verify go to the request queue and show as waiting.

**Red threads**

- Threads sag under their own weight and sway when a card moves, using the `physics` crate.
- When a chain gets confirmed, the thread draws itself across the board.
- With reduced motion or low effects, the finished thread simply appears.

**Authorship**

- Tiny initials in the corner of a card, nothing more.
- History mode, on demand, colours everything by author and shows who added, deleted or approved what.
- Humans get a user icon in colour A. Agents get a generic robot icon in colour B, with the agent's name in history mode. No vendor logos.

## Front end tooling

Locked. This exact set was built together and run in Chromium, with 200 cards on the board.

| Job | Choice | Version |
|---|---|---|
| UI library | React, with the React Compiler on | 19.3 |
| Language | TypeScript, native compiler | 7.1 |
| Build and dev server | Vite, on Rolldown | 8.4 |
| Packages | pnpm | 12 |
| Routes | TanStack Router, file-based and typed | 1.172 |
| Server data | TanStack Query | 5.108 |
| Client state | Zustand | 5.1 |
| Styling | Tailwind CSS, with our tokens as CSS variables | 4.3 |
| Dialogs, menus, tooltips | Base UI: accessible and unstyled, so the theme is ours | 1.10 |
| Charts | uPlot | 1.6 |
| Long lists and the script tree | TanStack Virtual | 3.15 |
| Markdown preview | react-markdown | 10.1 |
| Lint and format | Oxlint (type-aware) and Oxfmt | 1.99, 0.84 |
| Tests | Vitest, Playwright | 5.1, 1.66 |
| Board, threads, animation | React Flow, PixiJS, Motion | 13.1, 8.24, 15.0 |

**Where state lives**

- **Data from the server:** TanStack Query only. Never copied into Zustand.
- **What the user is looking at** (run filter, selected card, history mode): the URL when it makes sense to share or reload it, otherwise Zustand.
- **Anything that changes every frame** (threads, camera, dragging): plain memory outside React. Neither Zustand nor React state.

**Rules**

- No Redux, Axios, Moment, Lodash, CSS-in-JS or form library. Forms are few and small; React handles them.
- No hand-written `useMemo` or `useCallback`, since the compiler does it, unless a profile shows a need.
- No tool that needs TypeScript's old programmatic API. TypeScript 7 broke `openapi-typescript` in the test build, which is why types come from `ts-rs`.
- Oxfmt is still before 1.0. Pin it exactly and update it alone, so formatting changes don't mix with real ones.
- Each route loads its own code. PixiJS, React Flow and the WASM file load only on the board.
- Budget: at most 150 kB gzipped for the first load, and 350 kB more for the board. The test build used about 130 kB and 300 kB. `just check` fails above it.
- Versions are pinned with a lockfile. Update them on purpose, together, once a month.
