/** The name printed on a key. */
export function KeyHint({ children }: { children: string }) {
  return (
    <kbd className="rounded-s border border-border-field px-1 font-ui text-sm font-medium">
      {children}
    </kbd>
  );
}
