# core

Domain types, ops, visibility, validation, red thread. See [domain.md](../../docs/domain.md).

- No I/O: no files, network, processes, environment, clock or async runtime. Take the time as an argument. A test checks the dependencies and modules.
- No dependency on another Redthread crate.
- Rules live here once. The op log, the API and MCP all use the same ones.
- Property tests on `apply`: replaying the log gives the stored board, and undo then redo gives the same board.
