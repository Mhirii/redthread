/* Line icons on a 16 px grid. The same thing always has the same icon. */
const shapes = {
  check: <path d="M3 8.5 6.5 12 13 4.5" />,
  clock: (
    <>
      <circle cx="8" cy="8" r="6" />
      <path d="M8 4.500V8l2.500 1.500" />
    </>
  ),
  close: <path d="M4 4l8 8M12 4l-8 8" />,
  eye: (
    <>
      <path d="M1.5 8S4 3.8 8 3.8 14.5 8 14.5 8 12 12.2 8 12.2 1.5 8 1.5 8Z" />
      <circle cx="8" cy="8" r="1.8" />
    </>
  ),
  warning: <path d="M8 2.5 14.5 13.5H1.5ZM8 6.5V10M8 11.8v.2" />,
};

export type IconName = keyof typeof shapes;

/** 15 next to text, 18 in an icon button, 22 alone. */
export function Icon({ name, size = 15 }: { name: IconName; size?: 15 | 18 | 22 }) {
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
