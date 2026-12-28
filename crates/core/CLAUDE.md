# core

Domain types, ops, visibility, validation, red thread. See [domain.md](../../docs/domain.md).

- No I/O: no files, network, processes, environment, clock or async runtime. Take the time as an argument. A test checks the dependencies and modules.
- No dependency on another Redthread crate.
- Rules live here once. The op log, the API and MCP all use the same ones.
- Property tests on `apply`: replaying the log gives the stored board, and undo then redo gives the same board.
- What an AI or algorithm may do is decided in `src/board/who.rs`, one function per choice.
- A new op doesn't pass the tests without a row in the table in `tests/board/who.rs` and a record in a format file.
- Never edit a file in `tests/format/`, and never rename anything that is stored. A change to the format raises `FORMAT` and adds a file.
- `tests/format/v5.jsonl` holds one record of every op, then the board they give. Tests in `web/` can read it from there.
- After changing a board type: `REGENERATE_TYPES=1 cargo test -p redthread-core typescript`.
