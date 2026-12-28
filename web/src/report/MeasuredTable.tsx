import type { ReportTable } from "../generated/ReportTable";
import { Table } from "../ui/Table";

/** A table as the server wrote it, with the same values as in the file. */
export function MeasuredTable({ label, table }: { label: string; table: ReportTable }) {
  const { columns, rows, note } = table;
  return (
    <>
      <Table
        label={label}
        columns={columns}
        rows={rows.map(([first, ...cells], index) => ({
          // Two can have the same name, one inside the other.
          id: String(index),
          name: first?.text ?? "",
          wrong: first?.over ?? false,
          cells: cells.map(({ text, over }) => ({ value: text, wrong: over })),
        }))}
      />
      {note ? <p className="mt-2 text-sm text-ink-muted">{note}</p> : null}
    </>
  );
}
