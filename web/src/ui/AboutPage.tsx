import licences from "virtual:licences";

import { fill, text } from "../text/en";
import abril from "../theme/fonts/AbrilFatface-LICENSE.txt?raw";
import bodoni from "../theme/fonts/BodoniModa-LICENSE.txt?raw";
import geist from "../theme/fonts/Geist-LICENSE.txt?raw";
import aurore from "../theme/fonts/LaBelleAurore-LICENSE.txt?raw";
import standard from "../theme/fonts/OldStandardTT-LICENSE.txt?raw";
import elite from "../theme/fonts/SpecialElite-LICENSE.txt?raw";
import { BoardLink } from "./BoardLink";
import { boxLook } from "./box";
import { List, ListRow } from "./List";
import { PageTitle } from "./PageTitle";

const words = text.about;

const TYPEFACES = [
  { name: "Abril Fatface", licence: abril },
  { name: "Bodoni Moda", licence: bodoni },
  { name: "Geist", licence: geist },
  { name: "La Belle Aurore", licence: aurore },
  { name: "Old Standard TT", licence: standard },
  { name: "Special Elite", licence: elite },
];

export function AboutPage() {
  return (
    <main className="mx-auto flex max-w-200 flex-col gap-6 p-6 pb-20">
      <header className="on-board">
        <PageTitle tab={words.tab}>{words.title}</PageTitle>
        <p className="mt-1 text-on-board-muted">
          {fill(words.version, { version: REDTHREAD_VERSION })}
        </p>
      </header>
      <section className={`flex flex-col gap-4 ${boxLook}`}>
        <h2 className="title text-xl">{words.typefaces}</h2>
        <List label={words.typefaces}>
          {TYPEFACES.map(({ name, licence }) => (
            <ListRow
              key={name}
              title={name}
              // Its first line says whose it is.
              detail={licence.trim().split("\n", 1)[0]}
              below={
                <details>
                  <summary className="w-fit cursor-pointer rounded-s text-sm font-medium">
                    {fill(words.licence, { name })}
                  </summary>
                  <p className="mt-3 wrap-anywhere whitespace-pre-wrap text-ink-muted">{licence}</p>
                </details>
              }
            />
          ))}
        </List>
      </section>
      <section className={`flex flex-col gap-4 ${boxLook}`}>
        <h2 className="title text-xl">{words.packages}</h2>
        <a
          href={licences}
          // Or Safari's Tab key skips it.
          tabIndex={0}
          className="w-fit rounded-s font-medium underline decoration-border-control underline-offset-3 hover:decoration-current"
        >
          {words.packageLicences}
        </a>
      </section>
      <BoardLink to="/">{words.back}</BoardLink>
    </main>
  );
}
