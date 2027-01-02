import { build } from "esbuild"
import { execFileSync } from "node:child_process"
import { fileURLToPath } from "node:url"
import { dirname, join } from "node:path"
const root = dirname(fileURLToPath(import.meta.url))
await build({ absWorkingDir: root, entryPoints: ["src/index.tsx"], outfile: "../web/ui.js", bundle: true, minify: true,
  format: "esm", platform: "browser", define: { "process.env.NODE_ENV": '"production"' }, legalComments: "linked",
  tsconfig: "tsconfig.json" })
execFileSync(join(root,"node_modules/.bin/tailwindcss"), ["-i", "src/index.css", "-o", "../web/ui.css", "--minify"], { cwd: root, stdio: "inherit" })
