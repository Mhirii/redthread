# Later

Known gaps left for later, one line each.

## Board

- **Undo after a colleague's change** (`web/src/board/`): when the newest step can't be undone because a colleague changed the same card, the older steps can't be undone either.
- **History of a card** (`crates/service/src/board.rs`): it reads every change of the board. With 3,200 changes that takes about 1.2 s.
- **A long text while the server restarts** (`web/src/api/boardApi.ts`): it is sent twice, and lost when both fail.
- **Fanned files** (`web/src/board/`): when a colleague removes a card while its files are fanned out, the page still counts them as fanned out.
- **Open boards in one browser** (`web/src/api/boardApi.ts`): each open board holds a connection. Over HTTP/1.1 a browser allows about six for each address, so a seventh tab waits.
- **A proxy in front of the server** (`crates/api/src/board.rs`): nginx may hold live updates back, because no header tells it not to.
- **Name of a problem** (`web/src/board/`): no screen makes it public, so clients see the problem without its name.

## Detection

## Upload and storage

## Security
