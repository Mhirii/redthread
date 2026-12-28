/* Every component in every state, for the browser tests and for comparing with the design. It is
   built on its own and never reaches the product. */
import babel from "@rolldown/plugin-babel";
import tailwindcss from "@tailwindcss/vite";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { defineConfig } from "vite";

import { physics } from "../scripts/physics.mjs";

export default defineConfig({
  plugins: [react(), babel({ presets: [reactCompilerPreset()] }), tailwindcss(), physics()],
  build: { outDir: "dist" },
  preview: {
    // The same as the server's, so that a component that breaks it is found here.
    headers: {
      "Content-Security-Policy":
        "default-src 'self'; img-src 'self' blob:; script-src 'self' 'wasm-unsafe-eval'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; object-src 'none'",
    },
  },
});
