/* Line icons on a 16 px grid. The same thing always has the same icon. */
const shapes = {
  change: <path d="M2 5.5h11M10 2.5l3 3-3 3M14 10.5H3" />,
  check: <path d="M3 8.5 6.5 12 13 4.5" />,
  clock: (
    <>
      <circle cx="8" cy="8" r="6" />
      <path d="M8 4.5V8l2.5 1.5" />
    </>
  ),
  close: <path d="M4 4l8 8M12 4l-8 8" />,
  down: <path d="M4 6l4 4 4-4" />,
  eye: (
    <>
      <path d="M1.5 8S4 3.8 8 3.8 14.5 8 14.5 8 12 12.2 8 12.2 1.5 8 1.5 8Z" />
      <circle cx="8" cy="8" r="1.8" />
    </>
  ),
  edit: <path d="M3 13l.7-3L10.5 3.2a1.6 1.6 0 0 1 2.3 2.3L6 12.3z" />,
  file: <path d="M4 2h5l3 3v9H4zM9 2v3h3" />,
  hypothesis: (
    <path d="M6 13.5h4M5.8 11.2C4.6 10.3 3.8 9 3.8 7.3a4.2 4.2 0 0 1 8.4 0c0 1.7-.8 3-2 3.9z" />
  ),
  lock: (
    <>
      <rect x="3.5" y="7" width="9" height="6.5" rx="1.5" />
      <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
    </>
  ),
  note: <path d="M3 4h10M3 8h10M3 12h6" />,
  open: <path d="M6 3.5 10.5 8 6 12.5" />,
  open_question: <path d="M5.5 6a2.5 2.5 0 1 1 3.6 2.2C8.3 8.6 8 9.1 8 10M8 12.8v.2" />,
  person: (
    <>
      <circle cx="8" cy="5.5" r="2.7" />
      <path d="M3 13.5c.5-2.7 2.5-4 5-4s4.5 1.3 5 4" />
    </>
  ),
  recommendation: <path d="M2.5 8.5 6.5 12.5 13.5 4" />,
  redo: <path d="M13 6.5H6a3.5 3.5 0 0 0 0 7h4M10 3.5l3 3-3 3" />,
  right: <path d="M2.5 8h11M9.5 4l4 4-4 4" />,
  robot: (
    <>
      <rect x="3" y="5" width="10" height="8" rx="2" />
      <path d="M8 5V2.5M6 8.5v1M10 8.5v1" />
    </>
  ),
  root_cause: (
    <>
      <circle cx="8" cy="5.5" r="3.5" fill="currentColor" />
      <path d="M8 9v5.5" />
    </>
  ),
  runs: <path d="M3 13V8M6.5 13V4M10 13V7M13.5 13V2.5" />,
  symptom: <path d="M1.5 8h3l2-5 3 10 2-5h3" />,
  undo: <path d="M3 6.5h7a3.5 3.5 0 0 1 0 7H6M6 3.5l-3 3 3 3" />,
  warning: <path d="M8 2.5 14.5 13.5H1.5ZM8 6.5V10M8 11.8v.2" />,
};

export type IconName = keyof typeof shapes;

/** 15 next to text, 13 next to small text, 18 in an icon button, 22 alone, 24 on a card seen from
 *  further away. */
export function Icon({ name, size = 15 }: { name: IconName; size?: 13 | 15 | 18 | 22 | 24 }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
      className="flex-none"
    >
      {shapes[name]}
    </svg>
  );
}
