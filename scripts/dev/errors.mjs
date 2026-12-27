// A problem with a message meant for the person running the command.
export class DevError extends Error {}

export function warn(message) {
  process.stderr.write(`warning: ${message}\n`);
}
