import { Link } from "@tanstack/react-router";

import { text } from "../text/en";
import { focusRing } from "./Button";

export function NotFound() {
  return (
    <main className="flex flex-col items-start gap-3 p-6">
      <h1 className="text-xl font-semibold">{text.notFound.title}</h1>
      <Link to="/sessions" className={`text-action underline ${focusRing}`}>
        {text.notFound.back}
      </Link>
    </main>
  );
}

export function Broken() {
  return (
    <main className="p-6">
      <p role="alert">{text.broken}</p>
    </main>
  );
}
