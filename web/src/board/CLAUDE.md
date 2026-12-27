# board

Canvas, cards and threads. See [How the board is drawn](../../../docs/frontend.md#how-the-board-is-drawn).

- An idle board draws no frames. Start a loop only while something moves, and stop it after.
- Threads, camera and dragging live outside React's render loop, in neither Zustand nor React state.
- PixiJS, React Flow and the WASM file load only here, never in the first load.
- The PixiJS canvas ignores the mouse and reads the same colour tokens as the rest.
- Every feature works in low-effects mode, without WebGL.
- Clicking a suggested link never accepts it.
