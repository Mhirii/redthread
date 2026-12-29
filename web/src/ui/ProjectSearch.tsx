import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useEffect, useState } from "react";

import { searchQuery } from "../api/queries";
import type { FoundCard } from "../generated/FoundCard";
import type { FoundFile } from "../generated/FoundFile";
import type { FoundPiece } from "../generated/FoundPiece";
import type { SearchResult } from "../generated/SearchResult";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { SEARCH_WAITS } from "../theme/times";
import { boxLook } from "./box";
import { List, ListRow } from "./List";
import { ErrorNotice } from "./Notice";
import { RowLink } from "./RowLink";
import { runName } from "./runName";
import { TextField } from "./TextField";

const words = text.search;
/** One letter is everywhere. */
const SHORTEST = 2;

const Line = ({ pieces }: { pieces: readonly FoundPiece[] }) => (
  <p className="text-sm wrap-anywhere">
    {pieces.map((piece, at) =>
      piece.is_word ? (
        // oxlint-disable-next-line react/no-array-index-key -- the line never changes
        <mark key={at} className="rounded-s bg-transparent font-semibold text-inherit tint-press">
          {piece.text}
        </mark>
      ) : (
        piece.text
      ),
    )}
  </p>
);

const Found = ({ title, where, line }: { title: ReactNode; where: string; line: FoundPiece[] }) => (
  <ListRow
    title={title}
    detail={where}
    below={line.length > 0 ? <Line pieces={line} /> : undefined}
  />
);

function Card({ card }: { card: FoundCard }) {
  const kind = card.kind === "evidence" ? words.kinds.evidence : text.board.kinds[card.kind];
  return (
    <Found
      title={
        <RowLink
          to="/campaigns/$campaign/board"
          params={{ campaign: card.campaign }}
          search={{ card: card.id }}
        >
          {card.title || kind}
        </RowLink>
      }
      where={fill(words.card, { kind, campaign: card.campaign_name })}
      line={card.line}
    />
  );
}

function File({ file }: { file: FoundFile }) {
  const run = runName({ name: file.run_name, number: file.run_number });
  return (
    <Found
      title={
        <RowLink
          to={file.kind === "jmx" ? "/runs/$run/script" : "/runs/$run"}
          params={{ run: file.run }}
        >
          {file.name}
        </RowLink>
      }
      where={fill(words.file, { kind: words.kinds[file.kind], campaign: file.campaign_name, run })}
      line={file.line}
    />
  );
}

export function SearchResults({ found: { cards, files, more } }: { found: SearchResult }) {
  const all = cards.length + files.length;
  return (
    <>
      <p aria-live="polite" className={all > 0 ? "sr-only" : ""}>
        {all > 0 ? counted(words.found, all) : words.nothing}
      </p>
      {all > 0 ? (
        <List label={words.results}>
          {cards.map((card) => (
            <Card key={card.id} card={card} />
          ))}
          {files.map((file) => (
            <File key={file.id} file={file} />
          ))}
        </List>
      ) : null}
      {more ? <p className="text-ink-muted">{words.more}</p> : null}
    </>
  );
}

/** Finds the cards and files of a project by what is in them. */
export function ProjectSearch({ project, editor }: { project: string; editor: boolean }) {
  const [typed, setTyped] = useState("");
  const [asked, setAsked] = useState("");
  const wanted = typed.trim();
  const isLong = wanted.length >= SHORTEST;
  useEffect(() => {
    const rest = setTimeout(() => {
      setAsked(wanted);
    }, SEARCH_WAITS);
    return () => {
      clearTimeout(rest);
    };
  }, [wanted]);
  const search = useQuery({
    ...searchQuery(project, asked),
    enabled: isLong && asked.length >= SHORTEST,
  });
  return (
    <search className={`flex flex-col gap-4 ${boxLook}`}>
      <TextField
        type="search"
        label={words.label}
        hint={editor ? words.hint : words.hintViewer}
        value={typed}
        autoComplete="off"
        onChange={(event) => {
          setTyped(event.currentTarget.value);
        }}
      />
      {isLong ? <ErrorNotice error={search.error} /> : null}
      {isLong && search.data && !search.error ? <SearchResults found={search.data} /> : null}
    </search>
  );
}
