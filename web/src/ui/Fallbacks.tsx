import { Link } from "@tanstack/react-router";

import { text } from "../text/en";
import { Button } from "./Button";
import { Notice } from "./Notice";
import { PageTitle } from "./PageTitle";

export function NotFound() {
  return (
    <main className="flex flex-col items-start gap-3 p-6 on-board">
      <PageTitle tab={text.notFound.tab}>{text.notFound.title}</PageTitle>
      <Link to="/sessions" className="font-medium text-on-board-info underline underline-offset-3">
        {text.notFound.back}
      </Link>
    </main>
  );
}

export function Broken() {
  return (
    <main className="mx-auto flex max-w-200 flex-col gap-4 p-6 on-board">
      <PageTitle tab={text.broken.tab}>{text.broken.title}</PageTitle>
      <Notice
        tone="stopped"
        title={text.broken.what}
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
