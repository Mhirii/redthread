import type { RunReport } from "../api/report";
import { fill, text } from "../text/en";
import { Icon } from "../ui/Icon";
import { SmallChart } from "../ui/SmallChart";
import { steadyEnd } from "./steadyEnd";

const words = text.report.strip;

/** Without limits nothing is said about them, and some runs can't be judged. */
function verdictOf({ over, cannotBeJudged }: RunReport) {
  if (cannotBeJudged) return { says: words.notJudged, icon: null, ink: "text-ink-muted" } as const;
  if (over === null) return { says: words.noLimits, icon: null, ink: "text-ink-muted" } as const;
  if (over === 0) return { says: words.none, icon: "check", ink: "text-good" } as const;
  const says = fill(words.over, { count: String(over) });
  return { says, icon: "warning", ink: "text-symptom" } as const;
}

const largest = (values: readonly (number | null)[]) =>
  values.reduce<number>((most, value) => Math.max(most, value ?? 0), 0);

/** How each run went, at a glance. */
export function RunStrip({ runs }: { runs: readonly RunReport[] }) {
  const whole = runs.map(({ views }) => views.find(({ scenario }) => !scenario) ?? views[0]);
  const times = whole.map((view) => (view ? steadyEnd(view.time, view.hits) : []));
  const most = {
    users: largest(whole.map((view) => largest(view?.users ?? []))),
    time: largest(times.map(largest)),
  };
  return (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list
    <ul role="list" aria-label={words.label} className="run-strip border-y border-border-soft">
      {runs.map((run, index) => {
        const { id, name, load } = run;
        const { says, icon, ink } = verdictOf(run);
        const view = whole[index];
        return (
          <li key={id} className="py-3 pr-3 text-sm">
            {view ? (
              <SmallChart at={view.at} users={view.users} time={times[index] ?? []} most={most} />
            ) : null}
            <p className="mt-2 title text-lg wrap-anywhere">{name}</p>
            <p className="text-ink-muted">{load}</p>
            <p className={`flex items-center gap-1.5 font-semibold ${ink}`}>
              {icon ? <Icon name={icon} /> : null}
              {says}
            </p>
          </li>
        );
      })}
    </ul>
  );
}
