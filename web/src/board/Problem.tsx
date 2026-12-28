import "../theme/board.css";

/** The group that holds the cards about one thing. The board gives it its size. */
export function Problem({ name, line }: { name: string; line: string }) {
  return (
    <div className="problem">
      <div className="problem-head">
        <h2 className="problem-name">{name}</h2>
        <p className="problem-line">{line}</p>
      </div>
    </div>
  );
}
