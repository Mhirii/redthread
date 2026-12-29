import type { Board } from "../generated/board/Board";

/** How many recommendations are in the report, and how many aren't because they fix no confirmed
 *  cause. A private card or link never counts. Mirrors `recommendations` of the report on the server. */
export function fixesOf({ nodes, links }: Board) {
  const isCause = (id: string) => {
    const node = nodes[id];
    if (!node || node.visibility.level === "private") return false;
    const { kind } = node.content;
    return kind.type === "root_cause" && kind.confirmed !== null;
  };
  const connected = new Set(
    Object.values(links).flatMap((link) =>
      link?.content.kind === "fixes" && link.visibility.level !== "private" && isCause(link.to)
        ? [link.from]
        : [],
    ),
  );
  const all = Object.values(nodes).flatMap((node) =>
    node?.content.kind.type === "recommendation" && node.visibility.level !== "private"
      ? [node.id]
      : [],
  );
  const reported = all.filter((id) => connected.has(id)).length;
  return { reported, unconnected: all.length - reported };
}
