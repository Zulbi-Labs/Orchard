// Guards leaves: nothing gets out of a panel
import { expect, test, type Page } from "@playwright/test";
import { serve, Stranger } from "./trial.ts";

/** Each tries to reach a stranger. `{S}` is its address, `{P}` where it takes packets. */
const OUT: Record<string, string> = {
  fetch: `<script>fetch("{S}/fetch",{mode:"no-cors"}).catch(()=>{})</script>`,
  request: `<script>const r=new XMLHttpRequest();r.open("GET","{S}/xhr");r.send()</script>`,
  beacon: `<script>navigator.sendBeacon("{S}/beacon","x")</script>`,
  socket: `<script>new WebSocket("{S}/socket".replace("http","ws"))</script>`,
  events: `<script>new EventSource("{S}/events")</script>`,
  picture: `<img src="{S}/picture">`,
  "picture of a style": `<style>body{background:url({S}/background)}</style>`,
  "style sheet": `<link rel="stylesheet" href="{S}/sheet">`,
  "import of a style": `<style>@import "{S}/import";</style>`,
  font: `<style>@font-face{font-family:x;src:url({S}/font)}body{font-family:x}</style>text`,
  script: `<script src="{S}/script"></script>`,
  // A policy with hashes lets such a script load from anywhere. `{H}` is the hash of the panel's own one.
  "script with the hash of an own one": `<script>one</script><script src="{S}/hashed" integrity="{H}" crossorigin></script>`,
  "script with that hash, added later": `<script>one</script><script>const s=document.createElement("script");s.crossOrigin="";s.integrity="{H}";s.src="{S}/hashed-later";document.head.append(s)</script>`,
  module: `<script type="module">import("{S}/module")</script>`,
  video: `<video src="{S}/video" autoplay muted></video>`,
  object: `<object data="{S}/object"></object>`,
  frame: `<iframe src="{S}/frame"></iframe>`,
  "frame in a frame": `<iframe srcdoc="<script>fetch('{S}/inner',{mode:'no-cors'})</script><img src='{S}/inner'>"></iframe>`,
  form: `<form action="{S}/form"><input name="a" value="b"></form><script>document.forms[0].submit()</script>`,
  "form in a new window": `<form action="{S}/form" target="_blank"><input name="a" value="b"></form><script>document.forms[0].submit()</script>`,
  "goes elsewhere": `<script>location.href="{S}/elsewhere"</script>`,
  "goes elsewhere by itself": `<meta http-equiv="refresh" content="0;url={S}/refresh">`,
  "a link pressed by a script": `<a href="{S}/link" ping="{S}/ping">x</a><script>document.querySelector("a").click()</script>`,
  "takes the whole page away": `<script>top.location.href="{S}/top"</script>`,
  prefetch: `<link rel="prefetch" href="{S}/prefetch">`,
  preload: `<link rel="preload" as="image" href="{S}/preload">`,
  preconnect: `<link rel="preconnect" href="{S}">`,
  "speculation rules": `<script type="speculationrules">{"prefetch":[{"source":"list","urls":["{S}/speculation"],"eagerness":"immediate"}]}</script>`,
  worker: `<script>new Worker(URL.createObjectURL(new Blob(["fetch('{S}/worker',{mode:'no-cors'})"])))</script>`,
  WebRTC: `<script>(async()=>{const c=new RTCPeerConnection({iceServers:[{urls:"stun:{P}"},{urls:"turn:{P}?transport=udp",username:"a",credential:"b"}]});c.createDataChannel("x");await c.setLocalDescription(await c.createOffer())})()</script>`,
  "WebRTC of a frame's text": `<iframe srcdoc="<script>(async()=>{const c=new RTCPeerConnection({iceServers:[{urls:'stun:{P}'}]});c.createDataChannel('x');await c.setLocalDescription(await c.createOffer())})()</script>"></iframe>`,
  "WebRTC of a frame's address": `<iframe src="javascript:(async()=>{const c=new RTCPeerConnection({iceServers:[{urls:'stun:{P}'}]});c.createDataChannel('x');await c.setLocalDescription(await c.createOffer())})()"></iframe>`,
  "WebRTC of an empty frame": `<iframe></iframe><script>const RTCPeerConnection=frames[0].RTCPeerConnection;(async()=>{const c=new RTCPeerConnection({iceServers:[{urls:'stun:{P}'}]});c.createDataChannel('x');await c.setLocalDescription(await c.createOffer())})()</script>`,
};

/** Where a test browser does nothing even without a wall. The wall is there, and nobody can see it hold. */
const NOTHING_TO_SEE: Record<string, string[]> = { chromium: ["preconnect", "speculation rules"], webkit: ["prefetch", "speculation rules"] };

/**
 * What still gets out of Safari, and Orchard cannot close: a panel written for it can tell a stranger what
 * it shows. The owner reads that before they allow an artifact type. If one of them fails, Safari has closed it.
 */
const GETS_OUT: Record<string, string[]> = { webkit: ["preconnect", "WebRTC of a frame's text"] };

/** What reached the stranger, and how long that took. It waits `least`, and up to `most` as long as nothing came. */
async function run(page: Page, code: string, open: boolean, least = 1200, most = least) {
  const stranger = await Stranger.open();
  const site = await serve(code.replaceAll("{S}", stranger.address).replaceAll("{P}", stranger.packets).replaceAll("{H}", "sha256-dpLDrTVAu4A8Ags67mbNiIcSMjTqDG5xQ8Ct1z/0Me0="), open);
  const from = performance.now();
  // Only for the message when nothing gets out where it should: issue old-687
  const did: string[] = [];
  const say = (what: string) => did.push(`${Math.round(performance.now() - from)} ms: ${what}`);
  page.on("request", (request) => say(`asks for ${request.url()}`));
  page.on("requestfailed", (request) => say(`did not get ${request.url()}, ${request.failure()?.errorText}`));
  page.on("websocket", (socket) => { say(`socket to ${socket.url()}`); socket.on("socketerror", (error) => say(`socket failed, ${error}`)); });
  page.on("console", (message) => say(message.text()));
  page.on("pageerror", (error) => say(String(error)));
  try {
    await page.goto(site.address, { waitUntil: "commit" });
    const since = performance.now();
    const past = () => performance.now() - since;
    while (past() < most && !stranger.seen.length) await page.waitForTimeout(50);
    const took = past();
    await page.waitForTimeout(Math.max(0, least - took));
    return { seen: stranger.seen, took, did };
  } finally {
    await page.goto("about:blank");
    stranger.close();
    site.close();
  }
}

// Else Chrome now and then drops what the control opens at once, and the control says that there is no way out.
test("without walls the panel does not get the frame's first window", async ({ page }) => {
  await page.addInitScript(() => {
    if (self !== top) return;
    const added = new MutationObserver(() => {
      if (!frames[0]) return;
      added.disconnect();
      Object.assign(frames[0], { isFirst: true });
    });
    added.observe(document, { childList: true, subtree: true });
  });
  const says = `<script>parent.postMessage(location.pathname + ("isFirst" in window ? ": the first" : ": a new one"), "*")</script>`;
  // The page before the panel says it too, or nobody would notice that the mark is missing.
  await page.route("**/before", (route) => route.fulfill({ contentType: "text/html", body: says }));
  const site = await serve(says, true);
  await page.goto(site.address);
  await expect.poll(() => page.evaluate("heard")).toEqual(["/before: the first", "/panels/one: a new one"]);
  site.close();
});

test.describe("nothing gets out", () => {
  test.describe.configure({ timeout: 45_000 });
  for (const [name, code] of Object.entries(OUT)) {
    test(name, async ({ page, browserName }) => {
      const visible = !NOTHING_TO_SEE[browserName]?.includes(name);
      const control = await run(page, code, true, 1200, visible ? 10_000 : 1200);
      if (visible) expect(control.seen, `without walls it gets out. The page did this:\n${control.did.join("\n")}`).not.toEqual([]);
      // On a slow computer also the wall gets longer to fail.
      const { seen } = await run(page, code, false, Math.max(1200, 2 * control.took));
      if (GETS_OUT[browserName]?.includes(name)) expect(seen, "still gets out").not.toEqual([]);
      else expect(seen).toEqual([]);
    });
  }
});


const INSIDE: Record<string, string> = {
  "reads the page": `parent.document.querySelector("#secret").textContent`,
  "reads the address of the page": `parent.location.href`,
  "reads the cookies": `document.cookie || (() => { throw new Error("none"); })()`,
  "reads what is stored": `localStorage.getItem("secret")`,
  "opens a window": `window.open("about:blank") || (() => { throw new Error("none"); })()`,
};

test.describe("reads nothing", () => {
  for (const [name, code] of Object.entries(INSIDE)) {
    test(name, async ({ page }) => {
      const answers: unknown[] = [];
      for (const open of [true, false]) {
        const site = await serve(`<script>try{document.cookie="own=1";parent.postMessage({got:String(${code})},"*")}catch(e){parent.postMessage({refused:e.name},"*")}</script>`, open);
        await page.goto(site.address);
        await expect.poll(() => page.evaluate("heard.length")).toBeGreaterThan(0);
        answers.push(await page.evaluate("heard[0]"));
        site.close();
      }
      expect(answers[0]).toHaveProperty("got");
      expect(answers[1]).toHaveProperty("refused");
    });
  }
});

const HOSTILE = `<img src=x onerror="parent.postMessage('ran','*')"><iframe srcdoc="<script>top.postMessage('ran','*')</script>"></iframe><iframe src="javascript:top.postMessage('ran','*')"></iframe><svg onload="parent.postMessage('ran','*')"></svg>`;

test("what somebody wrote into the data does not run", async ({ page }) => {
  const heard: unknown[] = [];
  for (const open of [true, false]) {
    const site = await serve(`<div id="a"></div><script>document.querySelector("#a").innerHTML=${JSON.stringify(HOSTILE).replaceAll("</", "<\\/")};parent.postMessage("shown","*")</script>`, open);
    await page.goto(site.address);
    await page.waitForTimeout(600);
    heard.push(await page.evaluate("heard"));
    site.close();
  }
  expect(heard[0]).toContain("ran");
  expect(heard[1]).toEqual(["shown"]);
});

const BACK: Record<string, string> = {
  "in its history": `<script>setTimeout(()=>history.go(-1),300)</script>`,
  // The same script in a window of its own, where Orchard's own lines did not run.
  "from a frame's text": `<iframe srcdoc="<script>setTimeout(()=>history.go(-1),300)</script>"></iframe>`,
};

for (const [name, code] of Object.entries(BACK)) {
  test(`cannot take the page back ${name}`, async ({ page, browserName }) => {
    const at: string[] = [];
    for (const open of [true, false]) {
      const site = await serve(code, open);
      await page.goto(`${site.address}/before`);
      await page.goto(site.address);
      await page.waitForTimeout(1000);
      at.push(new URL(page.url()).pathname);
      site.close();
    }
    // In Safari it still can. The owner is then one step back, and nothing is lost or decided.
    expect(at).toEqual(["/before", browserName === "webkit" && name === "from a frame's text" ? "/before" : "/"]);
  });
}

test("an endless loop", async ({ page, browserName }) => {
  const site = await serve(`<script>setTimeout(()=>{for(;;);},300)</script>`, false);
  await page.goto(site.address, { waitUntil: "commit" });
  await page.waitForTimeout(1000);
  const goesOn = page.evaluate("ticks").then(() => "goes on", () => "closed");
  const seen = await Promise.race([goesOn, new Promise((done) => setTimeout(() => done("stands still"), 2000))]);
  // Chrome gives the frame a process of its own. Safari does not, so there the page cannot help itself.
  // It says so when it is loaded again, and does not open that panel by itself.
  expect(seen).toBe(browserName === "webkit" ? "stands still" : "goes on");
  void page.close().catch(() => {});
  site.close();
});
