import { useEffect, useRef } from "react";

import type { Reading } from "../api/evidence";
import type { Stroke } from "../generated/board/Stroke";
import { text, fill } from "../text/en";
import { Icon } from "../ui/Icon";
import { ErrorNotice } from "../ui/Notice";
import { Busy } from "../ui/Progress";
import { useBackend, useReading } from "./backend";
import type { FileLook } from "./detail";
import { Drawing, leftOut } from "./Drawing";
import { useNumeral } from "./numeral";
import { Strokes } from "./Sketch";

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

/** Drawn on a canvas until the server has it: the policy of the page lets an `img` show only what
 *  comes from the server. */
function Picture({ src, name }: { src: string | Blob; name: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    if (typeof src === "string") return undefined;
    let gone = false;
    const draw = async () => {
      const picture = await createImageBitmap(src);
      const sheet = canvas.current;
      if (sheet && !gone) {
        sheet.width = picture.width;
        sheet.height = picture.height;
        sheet.getContext("2d")?.drawImage(picture, 0, 0);
      }
      picture.close();
    };
    // A file that only calls itself a picture stays empty.
    draw().catch(() => {});
    return () => {
      gone = true;
    };
  }, [src]);
  const look = "drawing-space object-contain";
  if (typeof src !== "string") {
    // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- only a canvas shows a file under this policy
    return <canvas ref={canvas} role="img" aria-label={name} className={look} />;
  }
  return <img src={src} alt={name} draggable={false} className={look} />;
}

type ReadingProps = {
  name: string;
  /** Null while it is being read. */
  reading: Reading | null;
  strokes: readonly Stroke[];
  small?: boolean;
};

/** What was read from a file, whichever kind it is. */
export function ShowReading({ name, reading, strokes, small = false }: ReadingProps) {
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
        <Drawing name={name} drawing={reading.drawing} strokes={strokes} />
        {more > 0 && !small ? (
          <p className="text-sm text-ink-muted">{fill(words.more, { count: String(more) })}</p>
        ) : null}
      </>
    );
  }
  if (reading.type === "picture") {
    return (
      <div className="relative">
        <Picture src={reading.src} name={fill(words.picture, { name })} />
        <Strokes strokes={strokes} />
      </div>
    );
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

function Read({ file, small }: { file: FileLook; small: boolean }) {
  const { data, error } = useReading(file);
  if (error) {
    return (
      <div className="drawing-space grid content-center">
        <ErrorNotice error={error} />
      </div>
    );
  }
  const { title, strokes } = file;
  return <ShowReading name={title} reading={data ?? null} strokes={strokes} small={small} />;
}

/** Only what it shows. */
export const FileDrawing = ({ file }: { file: FileLook }) => <Read file={file} small />;

type Props = {
  file: FileLook;
  number: number;
  /** In the fan. */
  small?: boolean;
};

/** One file, with what it shows. */
export function EvidenceFile({ file, number, small = false }: Props) {
  const numeral = useNumeral();
  const { parts } = useBackend();
  return (
    <>
      <div className="file-head flex items-baseline gap-2">
        <span aria-hidden="true" className={`title ${small ? "text-lg" : "text-xl"}`}>
          {numeral(number)}
        </span>
        <span className="min-w-0 flex-1 truncate font-medium">{file.title}</span>
        <FileSide side={file.side} />
      </div>
      {parts.read ? <Read file={file} small={small} /> : null}
    </>
  );
}
