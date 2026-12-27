# ingest

JTL, JMX, JMeter log and CSV parsers. See [pipeline.md](../../docs/pipeline.md).

- Stream everything. Memory must not grow with file size.
- Every file may be an attack: the XML parser never loads external files or addresses, and depth, expansion and size have limits.
- Broken lines are skipped and counted, never dropped silently.
- An error says what is wrong, on which line, and how to fix it.
- Scrub credentials and tokens before anything is stored, logged or read by an agent.
- Test with files from `testgen` only.
