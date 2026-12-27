import { ApiFailure } from "../api/client";
import { text } from "../text/en";

/** What went wrong, read out at once by screen readers. Nothing when nothing did. */
export function ErrorMessage({ error }: { error: Error | null }) {
  if (!error) return null;
  const code = error instanceof ApiFailure ? error.code : "internal";
  // A newer server could answer with a code this page doesn't know.
  return (
    <p role="alert" className="text-sm text-danger">
      {text.errors[code] ?? text.errors.internal}
    </p>
  );
}

export function DoneMessage({ done, children }: { done: boolean; children: string }) {
  // Always present, so that screen readers notice the text arriving.
  return <output className="block text-sm text-success">{done ? children : null}</output>;
}
