import { useQuery } from "@tanstack/react-query";
import { Link, type LinkProps } from "@tanstack/react-router";
import { Fragment, type ReactNode } from "react";

import { projectQuery } from "../api/queries";
import type { Campaign } from "../generated/Campaign";
import { text } from "../text/en";
import { usePageTitle } from "./usePageTitle";

const words = text.bar;

type Place = "runs" | "board" | "report";

const linkLook =
  "rounded-m font-medium whitespace-nowrap transition-colors duration-(--speed-fast) hover:tint-hover active:tint-press";
const pageLook = `${linkLook} inline-flex min-h-(--control-m) flex-none items-center px-3 aria-[current=page]:bg-surface-selected aria-[current=page]:text-on-selected`;
/** Without it, a link to a campaign would also count as current on the pages under it. */
const EXACT = { exact: true, includeSearch: false };

type LinksProps = {
  campaign: string;
  /** Null on a page of the campaign that is none of the three. */
  here: Place | null;
  /** Not for someone who may only look. */
  canReport: boolean;
};

/** The pages of a campaign. */
export function CampaignLinks({ campaign, here, canReport }: LinksProps) {
  const pages = [
    ["runs", "/campaigns/$campaign"],
    ["board", "/campaigns/$campaign/board"],
    ["report", "/campaigns/$campaign/report"],
  ] as const;
  return (
    <nav aria-label={words.campaign} className="flex flex-none items-center gap-1">
      {pages
        .filter(([place]) => canReport || place !== "report")
        .map(([place, to]) => (
          <Link
            key={place}
            to={to}
            params={{ campaign }}
            // Or Safari's Tab key skips it.
            tabIndex={0}
            activeOptions={EXACT}
            aria-current={place === here ? "page" : undefined}
            className={pageLook}
          >
            {words[place]}
          </Link>
        ))}
    </nav>
  );
}

/** The heading of a page that has none of its own. */
function Heading({ tab, children }: { tab: string; children: string }) {
  return (
    <h1
      ref={usePageTitle(tab)}
      tabIndex={-1}
      className="min-w-0 truncate font-semibold outline-none"
    >
      {children}
    </h1>
  );
}

type Named = { id: string; name?: string | undefined };

type Step = { name: string; where: Pick<LinkProps, "to" | "params"> | null };

type Props = {
  /** A name that isn't known yet is left out. */
  project?: Named | undefined;
  campaign?: Named | undefined;
  run?: Named | undefined;
  /** The page itself, when it is none of the above. */
  name?: string | undefined;
  /** Makes `name` the page's heading, and names the browser's tab. */
  tab?: string;
  here: Place | null;
  canReport?: boolean;
  /** The page's main button and its tools. */
  end?: ReactNode;
};

/** The bar at the top of a page: the way here, and the pages of the campaign. */
export function PageBar({ project, campaign, run, name, tab, here, canReport, end }: Props) {
  const steps: Step[] = [];
  if (project?.name) {
    const where = { to: "/projects/$project", params: { project: project.id } } as const;
    steps.push({ name: project.name, where });
  }
  if (campaign?.name) {
    const where = { to: "/campaigns/$campaign", params: { campaign: campaign.id } } as const;
    steps.push({ name: campaign.name, where });
  }
  if (run?.name) {
    const where = { to: "/runs/$run", params: { run: run.id } } as const;
    steps.push({ name: run.name, where });
  }
  if (name) steps.push({ name, where: null });
  return (
    <header className="z-(--layer-panel) flex min-h-13.5 flex-none flex-wrap items-center gap-x-4 gap-y-1 border-b border-border-card bg-surface-bar pr-4 pl-5 text-on-bar max-lg:py-2 lg:h-13.5 lg:flex-nowrap">
      <Link
        to="/projects"
        tabIndex={0}
        activeOptions={EXACT}
        className={`title text-xl ${linkLook}`}
      >
        {words.home}
      </Link>
      <div className="flex max-w-full min-w-0 items-center gap-2">
        {steps.map(({ name: step, where }, index) => {
          const isLast = index === steps.length - 1;
          return (
            // oxlint-disable-next-line react/no-array-index-key -- two steps can have one name
            <Fragment key={index}>
              {index > 0 ? (
                <span aria-hidden="true" className="flex-none text-on-bar-muted">
                  /
                </span>
              ) : null}
              {!isLast && where ? (
                <Link
                  {...where}
                  tabIndex={0}
                  activeOptions={EXACT}
                  className={`min-w-0 truncate text-on-bar-muted ${linkLook}`}
                >
                  {step}
                </Link>
              ) : tab ? (
                <Heading tab={tab}>{step}</Heading>
              ) : (
                <span className="min-w-0 truncate font-semibold">{step}</span>
              )}
            </Fragment>
          );
        })}
      </div>
      {campaign ? (
        <CampaignLinks campaign={campaign.id} here={here} canReport={canReport ?? false} />
      ) : null}
      <div className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2 lg:flex-none lg:flex-nowrap">
        {end}
        <Link to="/sessions" tabIndex={0} className={pageLook}>
          {words.you}
        </Link>
      </div>
    </header>
  );
}

type CampaignBarProps = Omit<Props, "project" | "campaign" | "canReport"> & {
  /** Undefined until it is known. */
  campaign: Campaign | undefined;
};

/** The bar of a page inside a campaign. It asks for the project, for its name and the role. */
export function CampaignBar({ campaign, ...rest }: CampaignBarProps) {
  const project = useQuery({
    ...projectQuery(campaign?.project ?? ""),
    enabled: campaign !== undefined,
  });
  const role = project.data?.role;
  // Both names come at once, or the second would push the links away under the pointer.
  return (
    <PageBar
      {...(campaign && !project.isPending ? { campaign } : {})}
      {...(project.data ? { project: project.data } : {})}
      canReport={role !== undefined && role !== "view"}
      {...rest}
    />
  );
}
