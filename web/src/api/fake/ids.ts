/** An ID that is always the same for the same number. */
export const idOf = (number: number) =>
  `00000000-0000-4000-8000-${number.toString(16).padStart(12, "0")}`;
