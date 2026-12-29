import type { ReactNode } from "react";

export type Cell = { value: ReactNode; wrong?: boolean; strong?: boolean };

type Props = {
  label: string;
  /** The first one names the rows. */
  columns: readonly string[];
  rows: readonly { id: string; name: string; wrong?: boolean; cells: readonly Cell[] }[];
  /** Words instead of numbers: everywhere, or in the columns with these names. */
  words?: boolean | readonly string[];
};

/** Numbers in rows. Only what is wrong gets a colour. */
export function Table({ label, columns, rows, words = false }: Props) {
  const side = (column = "") =>
    (typeof words === "boolean" ? words : words.includes(column)) ? "text-left" : "text-right";
  return (
    <div className="overflow-x-auto">
      <table aria-label={label} className="w-full border-collapse tabular-nums">
        <thead>
          <tr>
            {columns.map((column, index) => (
              <th
                key={column}
                scope="col"
                className={`py-1 pr-3 text-sm font-medium text-ink-muted last:pr-0 ${index === 0 ? "text-left" : side(column)}`}
              >
                {column}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(({ id, name, wrong: isWrong = false, cells }) => (
            <tr key={id} data-row={id} className="border-t border-border-soft">
              <th
                scope="row"
                className={`py-2 pr-3 text-left wrap-anywhere ${isWrong ? "font-semibold text-cause" : "font-normal"}`}
              >
                {name}
              </th>
              {cells.map(({ value, wrong = false, strong = false }, index) => (
                <td
                  key={columns[index + 1]}
                  className={`py-2 pr-3 last:pr-0 ${side(columns[index + 1])} ${wrong ? "font-semibold text-cause" : ""} ${strong ? "font-semibold" : ""}`}
                >
                  {value}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
