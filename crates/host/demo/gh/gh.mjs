// The demo's `gh`, for what Orchard itself asks. It knows only `gh api` and `gh auth token`.
import { readFileSync } from "node:fs";
import { Refused, rest } from "../artifact-types/pull-request/github.mjs";

const [asks, ...args] = process.argv.slice(2);
if (asks === "auth") {
  process.stdout.write("a-made-up-token\n");
  process.exit();
}
const query = {};
let method = "GET";
let input = false;
let head = false;
let path;
while (args.length) {
  const word = args.shift();
  if (word === "--hostname") args.shift();
  else if (word === "--method") method = args.shift();
  else if (word === "--include") head = true;
  else if (word === "--input") input = Boolean(args.shift());
  else if (word === "--raw-field") Object.assign(query, Object.fromEntries([args.shift().split(/=(.*)/s).slice(0, 2)]));
  else path = word;
}
try {
  const answer = rest(method, path, query, input && JSON.parse(readFileSync(0, "utf8")));
  if (head) process.stdout.write("HTTP/2.0 200 OK\nX-Oauth-Scopes: repo, workflow\n\n");
  process.stdout.write(JSON.stringify(answer));
} catch (error) {
  if (!(error instanceof Refused)) throw error;
  process.stderr.write(`gh: ${error.message}\n`);
  process.exitCode = 1;
}
