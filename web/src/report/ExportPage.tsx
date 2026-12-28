import "../theme/deck.css";
import "../theme/panel.css";

import { Dialog } from "@base-ui/react/dialog";
import { type KeyboardEvent, type ReactNode, useId, useState } from "react";

import type { CampaignBoard } from "../api/board";
import type { Report, Version } from "../api/report";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { Button } from "../ui/Button";
import { PanelPart } from "../ui/SidePanel";
import { PickOne } from "../ui/PickOne";
import { TopBar } from "../ui/TopBar";
import { forClient } from "./clientSees";
import { type Length, markdownOf } from "./exported";
import { type SlideLook, slidesOf } from "./slides";

const words = text.report.export;
const WIDTH = 960;

export const FORMATS = ["pptx", "pdf", "markdown"] as const;
export type Format = (typeof FORMATS)[number];
export type Choices = { version: Version; format: Format; length: Length };

/** Scales a slide to its frame, outside React. */
const fit = (frame: HTMLDivElement | null) => {
  if (!frame) return undefined;
  const watch = new ResizeObserver(() => {
    frame.style.setProperty("--scale", String(frame.clientWidth / WIDTH));
  });
  watch.observe(frame);
  return () => {
    watch.disconnect();
  };
};

const captionOf = ({ name }: SlideLook, at: number) =>
  fill(text.report.numbered, { number: String(at + 1), title: name });

type LargeProps = {
  slides: readonly SlideLook[];
  at: number | null;
  onGo: (at: number) => void;
  onClose: () => void;
};

/** One slide as large as the window allows. */
function Large({ slides, at, onGo, onClose }: LargeProps) {
  const slide = at === null ? undefined : slides[at];
  const place = at ?? 0;
  const go = (by: number) => {
    onGo((place + by + slides.length) % slides.length);
  };
  const onKeyDown = ({ key }: KeyboardEvent) => {
    if (key === "ArrowRight") go(1);
    if (key === "ArrowLeft") go(-1);
  };
  return (
    <Dialog.Root
      open={slide !== undefined}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-(--layer-scrim) bg-scrim" />
        <Dialog.Viewport className="fixed inset-0 z-(--layer-dialog) grid place-items-center overflow-y-auto p-4">
          <Dialog.Popup
            onKeyDown={onKeyDown}
            className="rounded-l bg-surface-panel p-3 text-ink shadow-float outline-none"
          >
            <Dialog.Title className="sr-only">{slide ? captionOf(slide, place) : ""}</Dialog.Title>
            <div className="slide-large">
              <div ref={fit} className="slide-frame">
                {slide?.body}
              </div>
            </div>
            <div className="mt-3 flex flex-wrap items-center justify-center gap-2">
              <Button
                onClick={() => {
                  go(-1);
                }}
              >
                {words.previous}
              </Button>
              <span aria-live="polite" className="min-w-20 text-center tabular-nums">
                {fill(words.place, { at: String(place + 1), all: String(slides.length) })}
              </span>
              <Button
                onClick={() => {
                  go(1);
                }}
              >
                {words.next}
              </Button>
              <Dialog.Close render={<Button />}>{words.close}</Dialog.Close>
            </div>
          </Dialog.Popup>
        </Dialog.Viewport>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

function Slides({ slides }: { slides: readonly SlideLook[] }) {
  const [at, setAt] = useState<number | null>(null);
  return (
    <>
      <ol aria-label={words.slides} className="slides">
        {slides.map((slide, index) => (
          <li key={slide.id} className="relative pb-7">
            {/* A picture of it. Opened, it can be read. */}
            <div ref={fit} inert aria-hidden="true" className="slide-frame shadow-card">
              {slide.body}
            </div>
            <button
              type="button"
              onClick={() => {
                setAt(index);
              }}
              className="absolute inset-0 flex cursor-pointer items-end rounded-s text-left text-sm text-on-board-muted hover:text-on-board"
            >
              <span className="truncate">{captionOf(slide, index)}</span>
            </button>
          </li>
        ))}
      </ol>
      <Large
        slides={slides}
        at={at}
        onGo={setAt}
        onClose={() => {
          setAt(null);
        }}
      />
    </>
  );
}

type Props = {
  campaign: CampaignBoard;
  report: Report;
  choices: Choices;
  onChoose: (choices: Choices) => void;
  /** Goes to the client version, to decide or to correct something. */
  onReview: () => void;
  end: ReactNode;
};

/** How the export will look. The app can't make the files yet. */
export function ExportPage({ campaign, report, choices, onChoose, onReview, end }: Props) {
  const { version, format, length } = choices;
  const { written, client } = report;
  const why = useId();
  const isText = format === "markdown";
  const slides =
    isText || !written
      ? []
      : slidesOf(version === "client" ? forClient(campaign) : campaign, report, length);
  const doubts = client?.doubts.length ?? 0;
  const isEmpty = client !== null && !written?.findings.length && !written?.fixes.length;
  return (
    <div className="flex h-dvh flex-col bg-surface-board">
      <TopBar title={words.title} tab={fill(text.report.tab, { title: words.title })} end={end}>
        {null}
      </TopBar>
      <div className="export-columns min-h-0 flex-1 max-lg:overflow-y-auto">
        <aside
          aria-label={words.choices}
          className="border-border-card bg-surface-panel p-4 text-ink max-lg:border-b lg:overflow-y-auto lg:border-r"
        >
          <h2 className="sr-only">{words.choices}</h2>
          <PanelPart title={words.who}>
            <PickOne
              label={words.who}
              options={[
                { value: "internal", name: words.us },
                { value: "client", name: words.client },
              ]}
              chosen={version}
              onChoose={(value) => {
                onChoose({ ...choices, version: value === "client" ? "client" : "internal" });
              }}
            />
          </PanelPart>
          <PanelPart title={words.as}>
            <PickOne
              label={words.as}
              options={FORMATS.map((value) => ({ value, name: words.formats[value] }))}
              chosen={format}
              onChoose={(value) => {
                onChoose({ ...choices, format: FORMATS.find((one) => one === value) ?? format });
              }}
            />
          </PanelPart>
          <PanelPart title={words.length}>
            <PickOne
              label={words.length}
              options={[
                { value: "every", name: words.every },
                { value: "few", name: words.few },
              ]}
              chosen={length}
              onChoose={(value) => {
                onChoose({ ...choices, length: value === "few" ? "few" : "every" });
              }}
            />
          </PanelPart>
          <PanelPart title={isText ? words.inside : words.style}>
            <p className="text-ink-muted">{isText ? words.insideWhat : words.styleWhat}</p>
          </PanelPart>
          {isEmpty || doubts > 0 ? (
            <div className="mb-6 flex flex-col items-start gap-2 rounded-m border-notice border-symptom p-3">
              {isEmpty ? <p>{words.numbersOnly}</p> : null}
              {doubts > 0 ? <p>{counted(words.doubts, doubts)}</p> : null}
              <Button onClick={onReview}>{isEmpty ? words.choose : words.look}</Button>
            </div>
          ) : null}
          <Button look="main" size="l" disabled aria-describedby={why}>
            {isText ? words.downloadZip : counted(words.download, slides.length)}
          </Button>
          <p id={why} className="mt-2 text-sm text-ink-muted">
            {words.notYet}
          </p>
        </aside>
        <main className="on-board min-w-0 p-4 lg:overflow-y-auto lg:p-6">
          <h2 className="sr-only">{words.preview}</h2>
          {isText && written ? (
            <section
              // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- the arrow keys scroll it
              tabIndex={0}
              aria-label={words.preview}
              className="mx-auto max-w-205 rounded-l border border-border-control bg-surface-panel p-6 text-ink"
            >
              <pre className="font-ui whitespace-pre-wrap wrap-anywhere">
                {markdownOf(written, length, version)}
              </pre>
            </section>
          ) : (
            <Slides slides={slides} />
          )}
        </main>
      </div>
    </div>
  );
}
