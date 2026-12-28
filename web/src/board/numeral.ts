const PARTS = [
  ["X", 10],
  ["IX", 9],
  ["V", 5],
  ["IV", 4],
  ["I", 1],
] as const;

/** A file's number, as "VIII". */
export function numeral(number: number): string {
  let left = number;
  let result = "";
  for (const [letters, worth] of PARTS) {
    while (left >= worth) {
      result += letters;
      left -= worth;
    }
  }
  return result;
}
