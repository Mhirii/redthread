import type { ReactNode } from "react";

export function List({ label, children }: { label: string; children: ReactNode }) {
  return (
    <ul aria-label={label} className="flex flex-col">
      {children}
    </ul>
  );
}

type Props = {
  title: ReactNode;
  /** The second line. A row never has a third. */
  detail?: ReactNode;
  /** What state it is in, or what can be done with it. */
  end?: ReactNode;
  /** It is over, and only kept to be looked at. */
  past?: boolean;
};

export function ListRow({ title, detail, end, past = false }: Props) {
  return (
    <li
      className={`flex items-center gap-3 border-t border-border-soft px-2 py-3 ${past ? "text-ink-muted" : ""}`}
    >
      <div className="min-w-0 flex-1">
        <div className="font-medium wrap-anywhere">{title}</div>
        {detail ? <div className="text-sm text-ink-muted">{detail}</div> : null}
      </div>
      {end ? <div className="flex items-center gap-2 whitespace-nowrap">{end}</div> : null}
    </li>
  );
}
