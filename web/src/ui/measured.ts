/* Numbers as people read and type them. */

/** The end of an axis, so that half of it is a round number too. */
export function roundUp(value: number): number {
  if (value <= 0) return 1;
  const unit = 10 ** Math.floor(Math.log10(value));
  const steps = [1, 2, 4, 6, 8, 10];
  return unit * (steps.find((step) => step * unit >= value) ?? 10);
}

/** What someone typed as a number, with a comma or a point. Null when it isn't one. */
export function typedNumber(typed: string, whole = false): number | null {
  const trimmed = typed.trim();
  // Among whole numbers, "1,500" and "1.500" are fifteen hundred.
  const thousands = whole && /^\d{1,3}([,.]\d{3})+$/u.test(trimmed);
  const plain = thousands ? trimmed.replaceAll(/[,.]/gu, "") : trimmed.replace(",", ".");
  return /^\d+(\.\d+)?$/u.test(plain) ? Number(plain) : null;
}
