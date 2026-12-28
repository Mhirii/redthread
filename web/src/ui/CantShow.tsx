import type { UseQueryResult } from "@tanstack/react-query";

import { ApiFailure } from "../api/client";
import { text } from "../text/en";
import { BoardLink } from "./BoardLink";
import { Button } from "./Button";
import { NotFound } from "./Fallbacks";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";

/** Stands in for a page whose content didn't come. */
export function CantShow({
  title,
  what,
}: {
  title: string;
  what: Pick<UseQueryResult, "error" | "isFetching" | "refetch">;
}) {
  if (what.error instanceof ApiFailure && what.error.code === "not_found") return <NotFound />;
  return (
    <main className="mx-auto flex max-w-200 flex-col gap-4 p-6 on-board">
      <PageTitle tab={text.broken.tab}>{title}</PageTitle>
      <ErrorNotice error={what.error} />
      <div>
        <Button working={what.isFetching} onClick={() => void what.refetch()}>
          {text.loading.retry}
        </Button>
      </div>
      <BoardLink to="/projects">{text.notFound.back}</BoardLink>
    </main>
  );
}
