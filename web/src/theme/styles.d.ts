import type { CSSProperties } from "react";

/** Values that a style sheet reads from an element. */
export type Style = CSSProperties;

declare module "react" {
  interface CSSProperties {
    [name: `--${string}`]: string | number | undefined;
  }
}
