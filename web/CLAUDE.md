# web

React front end. See [frontend.md](../docs/frontend.md).

- The tooling is locked. Don't add a library without asking.
- No colours, sizes, corners, shadows, durations or fonts outside `src/theme/`, and no user-facing text outside the text files.
- Server data stays in TanStack Query, what the user looks at in the URL or Zustand, and what changes every frame outside React.
- No hand-written `useMemo` or `useCallback`: the compiler does it.
- Files in `src/generated/` are never edited by hand, and files in `src/routes/` stay thin. To write
  the API types again: `REGENERATE_TYPES=1 cargo test -p redthread-api generated`.
- A lint exception carries its reason: `// oxlint-disable-next-line <rule> -- <why>`.
- Browser tests run against the built binary: `node scripts/e2e.mjs`, after installing the browsers once
  with `pnpm --dir web exec playwright install chromium firefox webkit`.
- A new component, or a new state of one, also goes into `gallery/`. The browser tests check every state
  there for contrast, keys and focus.
