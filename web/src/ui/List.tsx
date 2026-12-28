import type { ReactNode } from "react";

export function List({ label, children }: { label: string; children: ReactNode }) {
  return (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list
    <ul role="list" aria-label={label} className="flex flex-col">
      {children}
    </ul>
  );
}

type Props = {
  title: ReactNode;
  /** The second line. */
  detail?: ReactNode;
  /** What state it is in, or what can be done with it. */
  end?: ReactNode;
  /** What went wrong with it, or something to fold out. */
  below?: ReactNode;
  /** It is over, and only kept to be looked at. */
  past?: boolean;
  /** `end` is wide, so it goes below the title when there is little room. */
  wideEnd?: boolean;
};

export function ListRow({ title, detail, end, below, past = false, wideEnd = false }: Props) {
  return (
    <li
      // For when what had the focus in it goes away.
      tabIndex={-1}
      className={`flex flex-wrap items-center gap-3 border-t border-border-soft px-2 py-3 ${past ? "text-ink-muted" : ""}`}
    >
      <div className={`min-w-0 grow ${wideEnd ? "basis-40" : "basis-0"}`}>
        <div className="font-semibold wrap-anywhere">{title}</div>
        {detail ? <div className="text-sm wrap-anywhere text-ink-muted">{detail}</div> : null}
      </div>
      {end ? (
        <div className="flex items-center gap-2 whitespace-nowrap">
          {typeof end === "string" ? <span className="text-sm text-ink-muted">{end}</span> : end}
        </div>
      ) : null}
      {below ? <div className="basis-full">{below}</div> : null}
    </li>
  );
}
