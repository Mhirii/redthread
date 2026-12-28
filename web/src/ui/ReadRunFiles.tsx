import type { ReadFile } from "../api/results";
import { fill, text } from "../text/en";
import { size } from "../text/size";
import { boxLook } from "./box";
import { Button } from "./Button";
import { FileLine } from "./FileLine";
import { List, ListRow } from "./List";

const words = text.files;
const own = text.results.files;

/** What was decided about a broken file. */
export type Decision = "used" | "left_out";

type Props = {
  files: readonly ReadFile[];
  decided: ReadonlyMap<string, Decision>;
  onDecide: (name: string, decision: Decision | null) => void;
  onRemove: (name: string) => void;
};

/** The files of a run that is read, with what was found in each. */
export function ReadRunFiles({ files, decided, onDecide, onRemove }: Props) {
  const press = (name: string, action: string, run: () => void) => (
    <Button size="s" aria-label={fill(words.aboutFile, { action, name })} onClick={run}>
      {action}
    </Button>
  );
  const actions = ({ name, wrong }: ReadFile) => {
    if (!wrong) return null;
    if (wrong === "unknown") {
      return press(name, words.remove, () => {
        onRemove(name);
      });
    }
    if (decided.has(name)) {
      return press(name, own.change, () => {
        onDecide(name, null);
      });
    }
    return (
      <>
        {press(name, words.leaveOut, () => {
          onDecide(name, "left_out");
        })}
        {press(name, words.useAnyway, () => {
          onDecide(name, "used");
        })}
      </>
    );
  };
  return (
    <section aria-labelledby="files" className={`flex flex-col gap-4 ${boxLook}`}>
      <h2 id="files" className="title text-xl">
        {words.title}
      </h2>
      <List label={words.title}>
        {files.map((file) => {
          const decision = decided.get(file.name);
          return (
            <ListRow
              key={file.name}
              title={file.name}
              past={decision === "left_out"}
              detail={
                <>
                  {file.found ? <FileLine sign="good">{file.found}</FileLine> : null}
                  {file.also ? (
                    <FileLine {...(file.wrong ? { sign: "look" } : {})}>{file.also}</FileLine>
                  ) : null}
                  {decision ? (
                    <FileLine>{decision === "used" ? own.usedAnyway : words.leftOut}</FileLine>
                  ) : null}
                </>
              }
              end={size(file.size)}
              below={
                file.wrong ? <div className="flex flex-wrap gap-2">{actions(file)}</div> : null
              }
            />
          );
        })}
      </List>
    </section>
  );
}
