import { execFile } from "node:child_process";

// Runs a command and always resolves, with its exit code and output.
export function exec(command, args, { cwd, env, timeout = 60_000 } = {}) {
  return new Promise((resolve) => {
    execFile(
      command,
      args,
      { cwd, env, timeout, maxBuffer: 32 * 1024 * 1024 },
      (error, stdout, stderr) => {
        const code = error ? (typeof error.code === "number" ? error.code : 1) : 0;
        resolve({ code, stdout, stderr: stderr || error?.message || "" });
      },
    );
  });
}

export function lastLines(text, count = 5) {
  return text.trim().split("\n").slice(-count).join("\n");
}

// The end of a log without its stack frames, which would push the message out.
export function logTail(text, count = 8) {
  return lastLines(text.replace(/^\s+at .*\n/gm, ""), count);
}
