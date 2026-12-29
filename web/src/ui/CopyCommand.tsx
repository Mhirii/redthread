import { text } from "../text/en";
import { Button } from "./Button";
import { toast } from "./toast";

const words = text.claudeCode;

/** Puts a command for Claude Code in the clipboard. It names the run or the card by its ID. */
export function CopyCommand({ command }: { command: string }) {
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(command);
      toast({ message: words.copied });
    } catch {
      // Without HTTPS, a browser gives no page its clipboard.
      toast({ message: command, long: true });
    }
  };
  return <Button onClick={() => void copy()}>{words.copy}</Button>;
}
