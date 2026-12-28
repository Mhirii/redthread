import { text, fill } from "../text/en";
import { Icon } from "../ui/Icon";
import { ErrorNotice } from "../ui/Notice";
import { Busy } from "../ui/Progress";
import { useReading } from "./backend";
import type { FileLook } from "./detail";
import { Drawing, leftOut } from "./Drawing";
import { numeral } from "./numeral";

const words = text.board.panel.files;

export function FileSide({ side }: { side: FileLook["side"] }) {
  if (!side) return null;
  const isFor = side === "for";
  return (
    <span
      className={`flex flex-none items-center gap-1 text-sm font-medium ${isFor ? "text-good" : "text-symptom"}`}
    >
      <Icon name={isFor ? "check" : "close"} size={13} />
      {isFor ? words.forIt : words.againstIt}
    </span>
  );
}

function Read({ file, small }: { file: FileLook; small: boolean }) {
  const { data: reading, error } = useReading(file);
  if (error) {
    return (
      <div className="drawing-space grid content-center">
        <ErrorNotice error={error} />
      </div>
    );
  }
  if (!reading) {
    return (
      <div className="drawing-space grid place-items-center">
        <Busy>{words.loading}</Busy>
      </div>
    );
  }
  if (reading.type === "drawing") {
    const more = leftOut(reading.drawing);
    return (
      <>
        <Drawing name={file.title} drawing={reading.drawing} strokes={file.strokes} />
        {more > 0 && !small ? (
          <p className="text-sm text-ink-muted">{fill(words.more, { count: String(more) })}</p>
        ) : null}
      </>
    );
  }
  if (reading.type === "picture") {
    const alt = fill(words.picture, { name: file.title });
    return <img src={reading.src} alt={alt} className="drawing-space object-contain" />;
  }
  if (reading.type === "text") {
    return <p className="drawing-space overflow-y-auto whitespace-pre-line">{reading.text}</p>;
  }
  return (
    <div className="drawing-space grid content-center gap-1">
      <p className="font-medium">{words.missing}</p>
      {small ? null : <p className="text-sm text-ink-muted">{words.missingWhy}</p>}
    </div>
  );
}

type Props = {
  file: FileLook;
  number: number;
  /** In the fan. */
  small?: boolean;
};

/** One file, with what it shows. */
export function EvidenceFile({ file, number, small = false }: Props) {
  return (
    <>
      <div className="flex items-baseline gap-2">
        <span aria-hidden="true" className={`title ${small ? "text-lg" : "text-xl"}`}>
          {numeral(number)}
        </span>
        <span className="min-w-0 flex-1 truncate font-medium">{file.title}</span>
        <FileSide side={file.side} />
      </div>
      <Read file={file} small={small} />
    </>
  );
}
