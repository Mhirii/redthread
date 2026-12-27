import { type ComponentType, lazy, Suspense } from "react";

// Without its toasts the page still works, so a failed download is no reason to replace it.
const Toaster = lazy((): Promise<{ default: ComponentType }> =>
  import("./Toaster").catch(() => ({ default: () => null })),
);

/** Has to be on every page. It loads after the page and before the first toast, since a screen reader
 *  only reads what is added to a region it knows. */
export function Toasts() {
  return (
    <Suspense fallback={null}>
      <Toaster />
    </Suspense>
  );
}
