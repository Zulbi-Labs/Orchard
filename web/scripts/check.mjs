// Everything about the page that needs no browser: types, unit tests and the build. Without its
// packages it installs them from a store that was prepared before, and never from the network.
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { install, prepared } from "./offline.mjs";

const web = fileURLToPath(new URL("../", import.meta.url));

/** Starts it beside the others. What it says comes in one piece, and those that pass come first. */
function run(name, ...args) {
  const child = spawn(process.execPath, args, { cwd: web, stdio: ["ignore", "pipe", "pipe"] });
  const said = [];
  for (const from of [child.stdout, child.stderr]) from.on("data", part => said.push(part));
  return new Promise(done => child.on("error", error => done(error.message)).on("close", (code, signal) => done(code ?? signal)))
    .then(ended => ({ name, ended, said: Buffer.concat(said).toString() }));
}

// The sandbox of a check allows no port, so a test that opens one is refused everywhere and not only there.
const NO_PORT = `data:text/javascript,import { Server } from "node:net";
  Server.prototype.listen = () => { throw new Error("A unit test opens no port, because the sandbox of a check allows none."); };`;

// The dots alone do not say how many tests there were, nor which.
const NUMBERS = `data:text/javascript,export default async function* (events) {
  for await (const { type, data } of events) {
    if (type === "test:diagnostic") yield data.message + "\\n";
    if (process.env.ORCHARD_NAME_TESTS && ["test:pass", "test:fail"].includes(type) && data.details.type !== "suite") yield "\\n" + (type === "test:fail" ? "FAIL: " : data.skip === undefined ? "passed " : "skipped ") + data.name + "\\n";
  }
}`;

try {
  if (!existsSync(web + "node_modules/.modules.yaml")) {
    if (!prepared()) {
      console.error("The web packages are not installed. Run this once, then check again:\n\n  mise exec -- pnpm --dir web install --frozen-lockfile\n");
      console.error("Inside Orchard, docs/first-tasks/README.md says how to prepare them.");
      process.exit(1);
    }
    install();
  }
  await import("./contract.ts");
  const reporters = ["dot", NUMBERS].flatMap(name => ["--test-reporter", name, "--test-reporter-destination", "stdout"]);
  const parts = await Promise.all([
    run("Types", "scripts/typecheck.mjs"),
    run("Unit tests", "--import", NO_PORT, "--test", ...reporters, "tests/unit/*.test.ts"),
    // Not again while others read it, see check.mjs of the repository.
    ...(process.env.ORCHARD_PAGE_IS_BUILT ? [] : [run("Build", "node_modules/vite/bin/vite.js", "build", "--logLevel", "warn")]),
  ]);
  const failed = parts.filter(one => one.ended !== 0);
  for (const { said } of parts.filter(one => one.ended === 0)) process.stdout.write(said);
  for (const { name, ended, said } of failed) console.log(`\n${name} ended with ${ended}:\n${said.trimEnd()}`);
  if (failed.length > 0) process.exitCode = 1;
} catch (error) {
  console.error(error.message);
  process.exit(error.status ?? 1);
}
