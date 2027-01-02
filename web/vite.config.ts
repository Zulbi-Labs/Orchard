import { readFileSync, realpathSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, runnerImport, type UserConfig } from "vite";
import { contract, inputs, output } from "./scripts/contract.ts";
import { look } from "./scripts/look.ts";
import { tailwind } from "./scripts/tailwind.ts";

// Where the Host says it runs. It answers only to exactly this name, which not every system can
// look up, so the proxy connects to this computer and speaks as a page of that address.
const host = new URL(process.env.ORCHARD_HOST ?? "http://orchard.localhost:4777");
const path = (name: string) => fileURLToPath(new URL(name, import.meta.url));

// An unlink can arrive after even the parent directory has gone.
function canonical(file: string): string {
  try {
    return realpathSync.native(file);
  } catch (error) {
    const parent = dirname(file);
    if ((error as NodeJS.ErrnoException).code !== "ENOENT" || parent === file) return file;
    return join(canonical(parent), basename(file));
  }
}

export default defineConfig(async ({ mode, command }): Promise<UserConfig> => {
  // The page with every component. The development server has it at /components/. A build has it only
  // in this mode, in a folder of its own, so that tests can look at it under the strict policy.
  const parts = mode === "components";
  let loaded = readFileSync(output, "utf8");
  return {
    ...(parts ? { root: path("components"), publicDir: path("public") } : {}),
    plugins: [
      ...(parts ? [] : [look()]),
      tailwind([path("src"), ...(parts || command === "serve" ? [path("components")] : [])]),
      {
        name: "orchard-contract",
        configureServer(server) {
          const sources = inputs.map(canonical);
          const generated = canonical(output);
          server.watcher.add(inputs);
          server.watcher.on("all", (_, eventPath) => {
            const file = canonical(eventPath);
            if (file !== generated && !sources.some(input => file === input || file.startsWith(input + "/"))) return;
            contract();
            const current = readFileSync(output, "utf8");
            if (current === loaded) return;
            loaded = current;
            void server.restart();
          });
        },
      },
      // The mock is a development server. It is not part of the page, so no build can include it.
      ...(mode === "mock" && command === "serve" ? [(await runnerImport<typeof import("./mock/vite.ts")>(path("mock/vite.ts"))).module.mock()] : []),
    ],
    esbuild: { jsx: "automatic" },
    // What colors code loads each language only when it needs it.
    worker: { format: "es" },
    build: {
      target: "es2022", modulePreload: false, assetsInlineLimit: 0,
      // It comes from this computer, so one file is as good as several.
      chunkSizeWarningLimit: 1000,
      ...(parts ? { outDir: path(".components"), emptyOutDir: true } : {}),
      // Base UI marks its files for frameworks that draw on a server. The mark means nothing here.
      rollupOptions: { onwarn: (warning, warn) => { if (warning.code !== "MODULE_LEVEL_DIRECTIVE") warn(warning); } },
    },
    server: {
      host: "127.0.0.1",
      // Orchard chooses it when the owner tries a result, and nothing answers on another one.
      ...(process.env.PORT ? { port: Number(process.env.PORT), strictPort: true } : {}),
      proxy: Object.fromEntries(["/api", "/panels"].map((path) => [path, {
        target: `http://127.0.0.1:${host.port || 80}`,
        headers: { host: host.host },
        configure: (proxy) => proxy.on("proxyReq", (request) => {
          if (request.getHeader("origin")) request.setHeader("origin", host.origin);
        }),
      }])),
    },
  };
});
