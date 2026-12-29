---
name: watch-folder
description: Watch a folder, and take each new ZIP or folder of test files in it through analyze-test by itself, until you are stopped. Use it when someone wants results to go to Redthread as soon as they are dropped somewhere.
argument-hint: <folder>
disable-model-invocation: true
allowed-tools: mcp__plugin_redthread_redthread, Read, Glob, Grep, Skill, Agent, Bash(sh "${CLAUDE_PLUGIN_ROOT}/scripts/watch.sh" *), Bash(sh "${CLAUDE_PLUGIN_ROOT}/scripts/upload.sh" *), Bash(sh "${CLAUDE_PLUGIN_ROOT}/scripts/download.sh" *), Bash(unzip *), Bash(ls *), Bash(wc *), Bash(head *)
---

# Everything that lands in a folder

The folder: $ARGUMENTS

Repeat this until someone stops you:

1. Run `sh "${CLAUDE_PLUGIN_ROOT}/scripts/watch.sh" "<folder>"` with a timeout of 600000. It waits for something new that has stopped growing, and prints its path. What was there when it ran for the first time doesn't count. After 9 minutes with nothing new it says so: run it again at once, and write nothing.
2. Take the path through the skill `analyze-test`, with these differences:
   - **Ask nothing.** Nobody is there. Without limits in the files, and without confirmed ones in the campaign, go on without them: bring everything in, write the report with the numbers, and say that the limits are missing. Never make them up.
   - Unpack a ZIP to the folder with its name without `.zip`, beside it. The script knows that one, so it doesn't come back as new.
   - Use the campaign that fits the application and the test, so that a new run stands beside the older ones.
3. Say in three lines what happened: the run, the worst finding or that all limits were met, and what waits for a person. Then go back to 1.

- The script remembers what it gave you, in `.redthread-seen` in the folder. Something that failed doesn't come again: name it, and go on with the next one.
- A folder that doesn't hold a test: say so in one line, upload nothing, and go on.
- When the server can't be reached three times in a row, stop and say so.
