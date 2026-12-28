import babel from "@rolldown/plugin-babel";
import tailwindcss from "@tailwindcss/vite";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

import { licences } from "./scripts/notices.mjs";
import { physics } from "./scripts/physics.mjs";
import { version } from "./scripts/version.mjs";

export default defineConfig({
  define: { REDTHREAD_VERSION: JSON.stringify(version) },
  plugins: [
    // Must come before React's. The route tree goes where lint and format leave files alone.
    tanstackRouter({
      target: "react",
      autoCodeSplitting: true,
      generatedRouteTree: "./src/generated/routeTree.gen.ts",
    }),
    react(),
    babel({ presets: [reactCompilerPreset()] }),
    tailwindcss(),
    physics(),
    licences(),
  ],
  build: { manifest: true },
  test: { include: ["src/**/*.test.{ts,tsx}"] },
});
