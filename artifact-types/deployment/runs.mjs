// What runs at one place, from the deployments that GitHub knows there. It only thinks, and asks nobody.
//
// GitHub keeps no "this runs now". Several deployments of one place can be "active" at once, one can have no
// status at all, and old ones lose their statuses. So whatever could be there counts, unless a later one surely
// took its place.

const NEVER_BEGAN = ["QUEUED", "WAITING"];

/** `said` is the last word about it besides "inactive", because GitHub writes that one when another one succeeds. */
function read({ databaseId, commitOid, createdAt, task, latestEnvironment, statuses }, place) {
  const states = statuses.nodes;
  const now = states[0]?.state;
  const won = states.filter(({ state }) => state === "SUCCESS");
  const last = states.find(({ state }) => state !== "INACTIVE");
  const one = {
    id: databaseId, commit: commitOid, created: createdAt, now,
    said: last?.createdAt ?? createdAt, success: won[0]?.createdAt, since: won.at(-1)?.createdAt, address: won[0]?.environmentUrl,
  };
  const cut = statuses.totalCount > states.length;
  const isPlain = task === "deploy" && latestEnvironment?.toLowerCase() === place.toLowerCase();
  // One that began once and waits again can have left something there.
  const waits = !cut && states.some(({ state }) => NEVER_BEGAN.includes(state)) && states.every(({ state }) => ["INACTIVE", ...NEVER_BEGAN].includes(state));
  one.is = waits ? "waits" : isPlain ? sort(one, states, cut) : "unclear";
  return one;
}

function sort({ now, success }, states, cut) {
  if (now === undefined) return "silent";
  if (now === "SUCCESS") return "active";
  if (now === "INACTIVE") {
    // What it said after its last success can have changed something there.
    if (success) return states.find(({ state }) => state !== "INACTIVE").state === "SUCCESS" ? "withdrawn" : "unclear";
    return cut || states.every(({ state }) => state === "INACTIVE") ? "unclear" : "failed";
  }
  if (now === "IN_PROGRESS" || now === "PENDING") return "open";
  return now === "FAILURE" || now === "ERROR" ? "failed" : "unclear";
}

/** Whether `later` surely took the place of `one`: it began later, and `one` had nothing to say after that. */
function replaces(later, one) {
  if (!(one.created < later.created)) return false;
  if (one.is === "open" || one.is === "silent") return one.said < later.created;
  return (one.success && ["active", "withdrawn"].includes(one.is) ? one.success : one.said) < later.success;
}

const bySuccess = (one, other) => {
  const [first, second] = one.success === other.success ? [one.created, other.created] : [one.success, other.success];
  return first < second ? 1 : first > second ? -1 : 0;
};

/** What can be there again once `gone` was taken back: whatever nobody surely replaced before it. */
function before(gone, once, deployments) {
  const lost = deployments.filter((one) => one.now === "INACTIVE" && one.is === "unclear" && one.created < gone.created);
  const others = once.filter((one) => one !== gone);
  return [...others, ...lost].filter((one) => !others.some((later) => replaces(later, one)));
}

/**
 * `ended` is the ID of the one that ended last of all, and `isCut` says that there are older ones than `all`. One of
 * those can be there only if it ended after the newest success, because each deployment here was created later, or if
 * the newest success is away.
 *
 * `runs` are those that are there now, and nobody knows which one if they differ. `maybe` are others that can have
 * changed something there since. `sure` is false if nobody says that one of `runs` is there.
 */
export function whatRuns(all, place, isCut, ended) {
  const deployments = all.map((one) => read(one, place));
  const once = deployments.filter(({ is }) => is === "active" || is === "withdrawn").sort(bySuccess);
  const isHidden = isCut && (once[0]?.id !== ended || once[0].is !== "active");
  const left = (some) => some.filter((one) => !once.some((later) => replaces(later, one)));

  const active = once.filter(({ is }) => is === "active");
  // Another one that succeeded later says that this one is away for good.
  const away = once.find((one) => one.is === "withdrawn" && !active.some(({ success }) => success > one.success));
  const maybe = left(deployments.filter(({ is }) => ["open", "silent", "failed", "unclear"].includes(is)));
  const has = (...sorts) => maybe.filter(({ is }) => sorts.includes(is));
  // Any other success makes it inactive, also one of a mere migration. Then it can still be there.
  const takenBack = has("unclear").length ? undefined : away;
  // Somebody took the newest one away. What was there before may be back, and nobody says so.
  const runs = away ? [...new Set([...(takenBack ? [] : [away]), ...active, ...before(away, once, deployments)])] : left(active);
  const sure = !isHidden && !away && runs.length > 0;
  const top = away ?? runs[0];
  // Without a word about these nobody can name the one that is there.
  const isKnown = sure && [...runs, ...has("silent", "unclear")].every(({ commit }) => commit === top.commit);

  let state = "nothing";
  if (has("open").length) state = "deploying";
  else if (isHidden && !maybe.some(({ id }) => id === ended)) state = "unknown";
  else if (sure ? !isKnown : has("silent", "unclear").length) state = "unknown";
  else if (has("failed").length) state = "failed";
  else if (takenBack) state = "taken_back";
  else if (sure) state = "runs";
  return {
    state, sure, isHidden, runs, maybe, takenBack, top,
    now: isKnown ? top : undefined,
    earlier: once.find((one) => top && one.commit !== top.commit),
    newest: deployments[0],
    sorts: new Map(deployments.map(({ id, is }) => [id, is])),
  };
}
