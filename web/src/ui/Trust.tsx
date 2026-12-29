import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { RunFile } from "../generated/RunFile";
import { text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { List, ListRow } from "./List";
import { trustOf } from "./trustOf";

const words = text.results.trust;

type Props = {
  result: AnalysisResult;
  files: readonly RunFile[];
  /** Goes to what the log says. */
  onLog: () => void;
};

/** One line about the test itself, and behind it the reasons and what nobody could check. */
export function Trust({ result, files, onLog }: Props) {
  const { says, isStrong, reasons, notes, unchecked } = trustOf(result, files);
  return (
    <details
      // It opens by itself when a strong reason comes later, such as with the log.
      key={String(isStrong)}
      open={isStrong}
      className="basis-full"
    >
      <summary
        className={`w-fit cursor-pointer rounded-s py-1 ${reasons.length > 0 ? "font-semibold text-on-board-warning" : "text-on-board-muted"}`}
      >
        {says}
      </summary>
      <div className={`mt-2 flex flex-col gap-3 text-ink ${boxLook}`}>
        {reasons.length > 0 ? (
          <List label={words.reasons}>
            {reasons.map(({ id, title, why, isInLog }) => (
              <ListRow
                key={id}
                title={title}
                detail={why}
                end={
                  isInLog ? (
                    <Button size="s" onClick={onLog}>
                      {words.toLog}
                    </Button>
                  ) : null
                }
              />
            ))}
          </List>
        ) : null}
        {[...notes, ...unchecked].map((line) => (
          <p key={line} className="text-sm">
            {line}
          </p>
        ))}
      </div>
    </details>
  );
}
