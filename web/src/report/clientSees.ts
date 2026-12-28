import type { CampaignBoard } from "../api/board";
import type { Board } from "../generated/board/Board";

/** Only what the client may see, in the words that a person last checked. */
export function asClientSees(board: Board): Board {
  const nodes = Object.entries(board.nodes).flatMap(([id, node]) =>
    node?.visibility.level === "public"
      ? [[id, { ...node, content: node.visibility.shown }] as const]
      : [],
  );
  const isThere = (id: string) => board.nodes[id]?.visibility.level === "public";
  const links = Object.entries(board.links).flatMap(([id, link]) =>
    link?.visibility.level === "public" && isThere(link.from) && isThere(link.to)
      ? [[id, { ...link, content: link.visibility.shown }] as const]
      : [],
  );
  const problems = Object.entries(board.problems).flatMap(([id, problem]) =>
    problem?.visibility.level === "public"
      ? [[id, { ...problem, name: problem.visibility.shown }] as const]
      : [],
  );
  return {
    seq: board.seq,
    problems: Object.fromEntries(problems),
    nodes: Object.fromEntries(nodes),
    links: Object.fromEntries(links),
    // Neither the team's own text nor what the AI suggests is for the client.
    paragraphs: {},
    proposals: {},
  };
}

export const forClient = (campaign: CampaignBoard): CampaignBoard => ({
  ...campaign,
  board: asClientSees(campaign.board),
});
