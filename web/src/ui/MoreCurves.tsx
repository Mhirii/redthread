import { useState } from "react";

import type { MetricCurve } from "../generated/MetricCurve";
import { text } from "../text/en";
import { counted } from "../text/when";
import { Icon } from "./Icon";
import { TextField } from "./TextField";

const words = text.results.metrics.more;
/** With more names than this, one can look for one. */
const MANY = 20;

type Props = {
  files: readonly { file: string; curves: readonly MetricCurve[] }[];
  nameOf: (file: string) => string;
  isPicked: (curve: MetricCurve) => boolean;
  /** Draws it, or takes it away again. */
  onPick: (curve: MetricCurve) => void;
};

/** The curves that have no place on the page until someone picks them. */
export function MoreCurves({ files, nameOf, isPicked, onPick }: Props) {
  const [looked, setLooked] = useState("");
  const count = files.reduce((sum, { curves }) => sum + curves.length, 0);
  const isMany = count > MANY;
  const wanted = isMany ? looked.trim().toLowerCase() : "";
  const found = files.flatMap(({ file, curves }) => {
    // In some exports only the file says what is measured, and its curves are named after servers.
    const own = nameOf(file).toLowerCase().includes(wanted)
      ? curves
      : curves.filter(({ name }) => name.toLowerCase().includes(wanted));
    return own.length > 0 ? [{ file, curves: own }] : [];
  });
  return (
    <details>
      <summary className="w-fit cursor-pointer rounded-s py-1 font-medium">
        {counted(words.title, count)}
      </summary>
      <div className="mt-2 flex flex-col gap-3">
        <p className="text-sm text-ink-muted">{words.how}</p>
        {isMany ? (
          <TextField
            label={words.find}
            value={looked}
            onChange={({ target }) => {
              setLooked(target.value);
            }}
          />
        ) : null}
        <div className="flex max-h-100 flex-col gap-4 overflow-y-auto rounded-m border border-border-control p-3">
          {found.map(({ file, curves }) => (
            <section key={file} aria-label={nameOf(file)}>
              <h3 className="mb-1 font-semibold wrap-anywhere">{nameOf(file)}</h3>
              <ul className="grid gap-x-4 sm:grid-cols-2">
                {curves.map((curve) => (
                  <li key={curve.name}>
                    <button
                      type="button"
                      // Or Safari's Tab key skips it.
                      tabIndex={0}
                      aria-pressed={isPicked(curve)}
                      onClick={() => {
                        onPick(curve);
                      }}
                      className="flex min-h-(--control-s) w-full cursor-pointer items-center gap-2 rounded-s px-2 py-1 text-left wrap-anywhere hover:tint-hover aria-pressed:font-semibold aria-pressed:tint-hover"
                    >
                      <span className="min-w-0 flex-1">{curve.name}</span>
                      {isPicked(curve) ? <Icon name="check" /> : null}
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          ))}
          <output className={found.length > 0 ? "sr-only" : "text-ink-muted"}>
            {found.length > 0 ? "" : words.none}
          </output>
        </div>
      </div>
    </details>
  );
}
