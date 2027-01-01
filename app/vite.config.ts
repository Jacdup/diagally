import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";

// Include lightweight tags and a commit count even on an exact release tag.
// Source ZIPs have no Git metadata. Never pick up an enclosing repository.
const description = existsSync(new URL("../.git", import.meta.url))
  ? spawnSync("git", ["describe", "--tags", "--long"], { encoding: "utf8", cwd: import.meta.dirname }).stdout?.trim()
  : undefined;

// Tauri loads the dev server from a fixed port and shows Rust errors itself.
export default defineConfig({
  plugins: [svelte()],
  define: { "import.meta.env.DIAGALLY_BUILD": JSON.stringify(description ?? "") },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
});
