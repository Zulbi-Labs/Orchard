// Type checks the page, and every sample response against the contract. An imported JSON file loses
// its exact words ("ready" becomes string), so each sample is copied into a TypeScript file first.
import "./contract.ts";
import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";
import { fileURLToPath } from "node:url";

const web = fileURLToPath(new URL("../", import.meta.url));

/** A sample is named after its type, with an optional ending: `task-stopped.json` is a `Task`. */
const TYPES = {
  session: "Session", inbox: "Inbox", projects: "Project[]", project: "Project", tasks: "TaskSummary[]", task: "Task",
  revision: "DesignRevision", accounts: "Account[]", account: "Account", packs: "Pack[]", bundles: "Bundles", log: "LogLine[]",
  changes: "Changes", refusal: "Refusal", changed: "Changed",
};

const lines = ['import type * as T from "../src/api/types.ts";'];
for (const file of readdirSync(web + "src/api/fixtures").filter((f) => f.endsWith(".json")).sort()) {
  const name = basename(file, ".json");
  const type = TYPES[name.split("-")[0]];
  if (!type) {
    console.error(`src/api/fixtures/${file} is not named after a type. Use one of: ${Object.keys(TYPES).join(", ")}.`);
    process.exit(1);
  }
  lines.push(`// ${file}`, `export const ${name.replaceAll("-", "_")}: T.${type} = ${readFileSync(web + "src/api/fixtures/" + file, "utf8").trim()};`);
}
// What the Host really sends, one list per type. Its contract test writes them.
for (const file of readdirSync(web + "src/api/fixtures/host").sort()) {
  const type = basename(file, ".json");
  lines.push(`// host/${file}`, `export const host_${type}: T.${type}[] = ${readFileSync(web + "src/api/fixtures/host/" + file, "utf8").trim()};`);
}
mkdirSync(web + ".generated", { recursive: true });
writeFileSync(web + ".generated/fixtures.ts", lines.join("\n") + "\n");

try {
  execFileSync(process.execPath, [web + "node_modules/typescript/bin/tsc", "-p", web], { stdio: "inherit" });
} catch (error) {
  process.exit(error.status ?? 1);
}
