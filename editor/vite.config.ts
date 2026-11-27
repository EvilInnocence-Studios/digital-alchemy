import fs from "node:fs";
import path from "node:path";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

/**
 * In Vite dev mode (`npm run dev`), injects the bearer token from `../target/dev-daemon.json`
 * (if present) into index.html so HMR works seamlessly against a running `da daemon`.
 * In production builds (`npm run build`), preserves `__DA_DAEMON_TOKEN__` verbatim so
 * `da-daemon` injects the live per-session token on `GET /`.
 */
function daDevTokenPlugin(): Plugin {
  return {
    name: "da-dev-token",
    transformIndexHtml(html, ctx) {
      if (!ctx.server) return html;
      const devDiscovery = path.resolve(__dirname, "../target/dev-daemon.json");
      if (fs.existsSync(devDiscovery)) {
        try {
          const info = JSON.parse(fs.readFileSync(devDiscovery, "utf-8"));
          if (typeof info.token === "string") {
            return html.replace("__DA_DAEMON_TOKEN__", info.token);
          }
        } catch {
          // Ignore malformed dev discovery file.
        }
      }
      return html;
    },
  };
}

export default defineConfig({
  plugins: [react(), daDevTokenPlugin()],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
  },
  server: {
    port: 5173,
    proxy: {
      "/v1": {
        target: "http://127.0.0.1:8765",
        changeOrigin: true,
      },
    },
  },
});
