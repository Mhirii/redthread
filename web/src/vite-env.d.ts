/// <reference types="vite/client" />

/** Put in by vite.config.ts. */
declare const REDTHREAD_VERSION: string;

/** The address of the WASM file, from scripts/physics.mjs. */
declare module "virtual:physics" {
  const address: string;
  export default address;
}

/** The address of the licences file, from scripts/notices.mjs. */
declare module "virtual:licences" {
  const address: string;
  export default address;
}
