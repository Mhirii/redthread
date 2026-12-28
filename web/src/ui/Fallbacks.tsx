import { Link } from "@tanstack/react-router";

import { text } from "../text/en";
import { Button } from "./Button";
import { Notice } from "./Notice";

export function NotFound() {
  return (
    <main className="flex flex-col items-start gap-3 p-6 text-on-board">
      <h1 className="title text-2xl">{text.notFound.title}</h1>
      <Link to="/sessions" className="font-medium text-on-board-info underline underline-offset-3">
        {text.notFound.back}
      </Link>
    </main>
  );
}

export function Broken() {
  return (
    <main className="mx-auto max-w-200 p-6">
      <Notice
        tone="stopped"
        title={text.broken}
        actions={
          <Button
            size="s"
            onClick={() => {
              location.reload();
            }}
          >
            {text.loading.retry}
          </Button>
        }
      />
    </main>
  );
}
