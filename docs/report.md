# Report

Formats, client and internal versions, structure.

Markdown is the single source.

- **v0:** Markdown, previewed in the platform.
- **Zip:** main report plus the other Markdown files, CSVs and PNGs.
- **v1:** PowerPoint built from the team template, then PDF converted from that deck.

**Two versions**

- **Internal:** built from public and internal items.
- **Client:** built from public items only. The AI that writes it never receives the hidden ones, so it can't hint at them. This is safer than telling it to keep quiet.
- Private items never go into a report.
- With an external agent, write the client version in a fresh session with a public-only token. A session that has already read internal items can let them slip.
- After writing, search the client version for the titles and distinctive values of internal items, and show any match before export.

**Leaving something out is fine; saying the opposite is not.** A separate check compares the client version with the internal items and warns the editor privately when they contradict each other, for example "all SLAs passed" when a hidden card shows the test was invalid. The editor decides what to change. The warning never appears in the report or to viewers.

Structure:

1. Summary and verdict against the SLAs
2. Campaign: runs, load model, environment
3. Results per run, compared with the baseline
4. Findings, one per red thread, from symptom to root cause
5. Recommendations, linked to the root causes they fix
6. Ruled out, and why
7. Open questions and unconfirmed hypotheses

Every claim references a node ID. Without AI, the report is filled from a template. An agent can then improve the wording through MCP.
