// Writes cases/*.json anew from the small GitHub of stand-in.mjs, because nobody types them by hand.
// It records whatever the program says, also something wrong. So read the difference before you keep it. The events are written here by a person.
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { GitHub, NOW, sha } from "./stand-in.mjs";

const HERE = import.meta.dirname;
const id = "github.com/R_kgDOShop/production";

async function step(github, ask, events) {
  github.requests = [];
  const env = { PATH: `${join(HERE, "cases/bin")}:${process.env.PATH}`, ORCHARD_TOKEN: "a-recorded-token", ORCHARD_OUTSIDE: await github.listen() };
  const program = spawn("node", ["main.mjs"], { cwd: HERE, env, stdio: ["pipe", "pipe", "inherit"] });
  program.stdin.end(JSON.stringify({ format: 1, ...ask }));
  const answers = Buffer.concat(await program.stdout.toArray()).toString().trim().split("\n").map((line) => JSON.parse(line)).slice(0, -1);
  github.server.close();
  if (github.wrong.length) throw new Error(github.wrong.join("\n"));
  const outside = github.requests.map(({ method, url, sent, status, headers, body }) => (
    { method, url, ...(sent && { sends: { variables: sent.variables } }), status, ...(Object.keys(headers).length && { headers: { date: NOW, ...headers } }), body }));
  return { ask, ...(outside.length && { outside }), answers, ...(events && { events }) };
}

const find = (github, text) => step(github, { question: "find", text });
const look = (github, changes, events) => step(github, { question: "look", artifacts: [{ id, ...(changes.length && { contains: changes }) }] }, events);

const CASES = {
  async find(github) {
    const steps = [];
    for (const text of [
      "https://github.com/cafe/shop/deployments/production", "github.com/Cafe/Shop/deployments/PRODUCTION", "https://github.com/cafe/shop/deployments/activity_log?environment=production",
      "https://github.com/cafe/shop/deployments/staging", "https://github.com/cafe/other/deployments/production", "https://github.com/cafe/shop/pull/12", "https://git.thief.example/cafe/shop/deployments/production",
    ]) steps.push(await find(github, text));
    return ["The address of a place finds it, also by its older address, and no strange address gets a sign-in", steps];
  },

  async contains(github) {
    github.deploy(sha(1), "SUCCESS");
    const steps = [await look(github, [])];
    steps.push(await look(github, [sha(2)]));
    const three = github.deploy(sha(3), "IN_PROGRESS");
    steps.push(await look(github, [sha(2), sha(3)], ["deploying", "deployment_seen"]));
    github.say(three, "SUCCESS", { url: "https://shop.cafe.example/" });
    steps.push(await look(github, [sha(2), sha(3)], ["change.arrived", "change.arrived", "deployed", "deployment_seen", "deployment_seen"]));
    github.deploy(sha(1), "SUCCESS");
    steps.push(await look(github, [sha(2), sha(3)], ["change.left", "change.left", "went_back", "deployed", "deployment_seen", "deployment_seen"]));
    github.deploy(sha(4), "IN_PROGRESS", "SUCCESS");
    steps.push(await look(github, [sha(2), sha(3)], ["change.arrived", "change.arrived", "deployed", "deployment_seen", "deployment_seen"]));
    return ["One deployment brings several merges, and an older commit that is deployed again takes them away", steps];
  },

  async taken_back(github) {
    github.deploy(sha(1), "SUCCESS");
    const three = github.deploy(sha(3), "SUCCESS");
    const steps = [await look(github, [sha(1), sha(3)])];
    github.say(three, "INACTIVE");
    steps.push(await look(github, [sha(1), sha(3)], ["change.left", "went_back", "deployment_seen"]));
    github.deploy(sha(4), "IN_PROGRESS", "FAILURE");
    steps.push(await look(github, [sha(1), sha(3)], ["deployment_failed", "deployment_seen"]));
    return ["The newest one was taken back, and after that another one failed", steps];
  },

  async nobody_knows(github) {
    const steps = [];
    github.deploy(sha(3), "SUCCESS");
    steps.push(await look(github, [sha(2)]));
    const [one, other] = [github.deploy(sha(1)), github.deploy(sha(4))];
    steps.push(await look(github, [sha(2)], ["nobody_knows", "deployment_seen", "deployment_seen"]));
    github.say(other, "SUCCESS", { keeps: true });
    github.say(one, "SUCCESS", { keeps: true });
    steps.push(await look(github, [sha(2)], ["deployed", "deployment_seen", "deployment_seen"]));
    github.say(one, "INACTIVE");
    steps.push(await look(github, [sha(2)], ["went_back", "deployment_seen"]));
    return ["One without a word about it, and two at once that are both active and differ, are no yes", steps];
  },

  async unknown(github) {
    github.deploy(sha(3), "SUCCESS");
    const steps = [await look(github, [sha(2)])];
    github.troubles = [{ on: "POST /graphql", does: () => ({ status: 403, headers: { "x-ratelimit-remaining": "0", "x-ratelimit-reset": "1798191000" }, body: { message: "API rate limit exceeded for user ID 7." } }) }];
    steps.push(await look(github, [sha(2)]));
    github.mayRead = false;
    steps.push(await look(github, [sha(2)]));
    github.mayRead = true;
    github.place = undefined;
    steps.push(await look(github, [sha(2)]));
    github.place = "production";
    github.parents.delete(sha(2));
    steps.push(await look(github, [sha(2)]));
    return ["A limit, a missing right and a deleted place leave the last reading, and a commit that GitHub lost is no yes and no no", steps];
  },
};

/** A short value stays on one line. */
function pretty(value, indent = "") {
  const flat = JSON.stringify(value);
  if (flat.length < 150 || typeof value !== "object") return flat;
  const inside = `${indent}  `;
  const all = Array.isArray(value) ? value.map((one) => pretty(one, inside)) : Object.entries(value).map(([name, one]) => `${JSON.stringify(name)}: ${pretty(one, inside)}`);
  const [open, close] = Array.isArray(value) ? "[]" : "{}";
  return `${open}\n${all.map((one) => inside + one).join(",\n")}\n${indent}${close}`;
}

for (const [name, run] of Object.entries(CASES)) {
  const [why, steps] = await run(new GitHub());
  writeFileSync(join(HERE, "cases", `${name}.json`), `${pretty({ why, steps })}\n`);
}
