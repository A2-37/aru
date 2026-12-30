// Temporary: 0.3.46 connects the agents, this build takes its place.
//   node try-update.mjs <new installer or Aru.app>
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { homedir } from "node:os";
import { join } from "node:path";
const NEW = process.argv[2], win = process.platform === "win32", H = homedir(), OUT = "shots", T = process.env.RUNNER_TEMP;
const exe = win ? join(process.env.LOCALAPPDATA, "Aru", "aru.exe") : "/Applications/Aru.app/Contents/MacOS/aru";
const data = win ? join(process.env.APPDATA, "dev.aru.app") : join(H, "Library/Application Support/dev.aru.app");
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (s, what, fn) => { const end = Date.now() + s * 1000; let why = ""; while (Date.now() < end) { try { const v = await fn(); if (v) return v; } catch (e) { why = e.message; } await sleep(400); } throw new Error(`${what}: not in ${s} s ${why}`); };
let bad = 0;
const ok = (good, what) => { bad += !good; console.log(good ? "PASS" : "FAIL", what); };
const run = (c, a) => execFileSync(c, a, { encoding: "utf8" }).trim();
const ui = (...a) => run(win ? "python" : "python3", [win ? "scripts/desktop_win.py" : "scripts/try-ui.py", ...a.map(String)]);
const shot = (n) => (win ? ui("shot", `${OUT}/${n}.jpg`) : run("screencapture", ["-x", `${OUT}/${n}.png`]));

// ---- Aru itself
let notch, main, browser;
const invoke = (p, c, a) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [c, a]);
const running = () => (win ? /aru\.exe/i.test(run("tasklist", ["/fi", "imagename eq aru.exe"])) : spawnSync("pgrep", ["-f", "Aru.app/Contents/MacOS/aru$"]).status === 0);
async function open() {
  if (win) {
    if (!running()) spawn(exe, [], { stdio: "ignore", detached: true }).unref();
    const { chromium } = await import("playwright-core");
    browser = await until(60, "debugging", () => chromium.connectOverCDP("http://127.0.0.1:9333"));
    const page = (n) => until(30, "a page", () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("w=notch") === n && p.url().includes("tauri.localhost")));
    notch = await page(true); main = await page(false);
    await sleep(3000);
  } else {
    run("open", ["/Applications/Aru.app"]);
    await sleep(15000);
  }
  if (!running()) throw new Error("Aru isn't running");
}
async function close() {
  spawnSync(...(win ? ["taskkill", ["/im", "aru.exe", "/f"]] : ["pkill", ["-f", "Aru.app"]]));
  await sleep(3000);
}
async function press(words, s) {
  await until(s, `"${words}" on screen`, () => {
    run("screencapture", ["-x", "/tmp/now.png"]);
    const click = (w) => ui("click", ...run("/tmp/mac-find", ["/tmp/now.png", w]).split(/\s+/));
    try { click(words); return true; } catch (e) {
      // The mouse was on the notch before the agent asked: it's open on Home, one click away.
      if (words === "Allow once") { click("Needs you"); console.log("opened from Home's Needs you"); }
      throw e;
    }
  });
}
/** Waits for the request on the notch and presses Allow once. */
async function allow(name) {
  if (win) {
    const hover = () => notch.evaluate(() => window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "notch:hover", payload: true }));
    const button = notch.getByRole("button", { name: "Allow once" }).first();
    await until(60, `${name} on the notch`, async () => { await hover(); return button.count(); });
    await sleep(700); shot(name);
    await button.click({ timeout: 8000 });
  } else {
    await sleep(3000); ui("move", 0.5, 10); await sleep(2000); shot(name);
    await press("Allow once", 45);
    await sleep(500); ui("move", 0.5, 800);
  }
}

// ---- OpenCode, with a stand-in model
const oc = join(T, "oc"); mkdirSync(oc, { recursive: true });
const cfg = join(H, ".config/opencode"); mkdirSync(cfg, { recursive: true });
for (const d of [".claude", ".codex"]) mkdirSync(join(H, d), { recursive: true });
writeFileSync(join(cfg, "opencode.json"), JSON.stringify({ model: "lab/m", small_model: "lab/m", provider: { lab: { npm: "@ai-sdk/openai-compatible", name: "Lab", options: { baseURL: "http://127.0.0.1:8396/v1", apiKey: "x" }, models: { m: { name: "m", tool_call: true, limit: { context: 100000, output: 4000 } } } } }, permission: { bash: "ask" } }));
http.createServer((q, s) => {
  let b = ""; q.on("data", (d) => (b += d)); q.on("end", () => {
    const j = JSON.parse(b), last = j.messages.at(-1), f = /MAKE:(\w+):/.exec(JSON.stringify(last))?.[1];
    const send = (delta, w = null) => s.write(`data: ${JSON.stringify({ id: "x", object: "chat.completion.chunk", created: 1, model: "m", choices: [{ index: 0, delta, finish_reason: w }] })}\n\n`);
    s.setHeader("content-type", "text/event-stream");
    if (last.role === "user" && f && j.tools?.some((t) => t.function.name === "bash")) { send({ role: "assistant", tool_calls: [{ index: 0, id: `c${Date.now()}`, type: "function", function: { name: "bash", arguments: JSON.stringify({ command: `echo hi > ${f}.txt`, description: "t" }) } }] }); send({}, "tool_calls"); }
    else { send({ role: "assistant", content: "DONE" }); send({}, "stop"); }
    s.end("data: [DONE]\n\n");
  });
}).listen(8396, "127.0.0.1");
const serve = (port) => spawn("opencode", ["serve", "--port", String(port)], { cwd: oc, shell: win, stdio: ["ignore", "inherit", "inherit"] });
async function opencode(port, f, what) {
  const post = async (w, b) => { const r = await fetch(`http://127.0.0.1:${port}${w}?directory=${encodeURIComponent(oc)}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(b) }); if (!r.ok) throw new Error(await r.text()); return r.json(); };
  const s = await until(60, "OpenCode", () => post("/session", {}));
  const done = post(`/session/${s.id}/message`, { parts: [{ type: "text", text: `MAKE:${f}:` }] }).catch(() => {});
  await allow(`opencode-${f}`);
  await Promise.race([done, sleep(30000)]);
  ok(existsSync(join(oc, `${f}.txt`)), what);
}
async function claude(n, what) {
  const p = spawn(process.execPath, ["scripts/agents-smoke/claude.mjs", join(T, n)], { stdio: "inherit" });
  const end = new Promise((r) => p.on("exit", r));
  await allow(n);
  ok((await end) === 0, what);
}
/** What the hook itself does, without an agent: how long, what it says. */
function bare(n, name = "UserPromptSubmit") {
  const began = Date.now();
  const r = spawnSync(exe, ["--aru-hook"], { input: JSON.stringify({ hook_event_name: name, session_id: "bare" + n, cwd: oc, prompt: "x" }), encoding: "utf8", timeout: 20000 });
  console.log(`bare ${n}: exit ${r.status} ${r.signal ?? ""} ${Date.now() - began} ms out ${JSON.stringify(r.stdout)} err ${JSON.stringify(r.stderr)}`);
}
async function part(what, fn) { try { await fn(what); } catch (e) { ok(false, `${what}: ${e.message.split("\n")[0]}`); shot("stuck-" + what.replace(/\W+/g, "-")); } if (existsSync("/tmp/claude-debug.txt")) { console.log(run("sh", ["-c", "grep -i -E 'hook|permission' /tmp/claude-debug.txt | cut -c1-400 | tail -40; rm /tmp/claude-debug.txt"])); } }
async function codex(what) {
  const line = JSON.parse(readFileSync(join(H, ".codex/hooks.json"), "utf8")).hooks.PermissionRequest[0].hooks[0].command;
  const p = spawn(line, { shell: win ? "powershell.exe" : "/bin/sh", stdio: ["pipe", "pipe", "inherit"] });
  let out = ""; p.stdout.on("data", (d) => (out += d));
  p.stdin.end(JSON.stringify({ hook_event_name: "PermissionRequest", session_id: "cx", cwd: oc, tool_name: "Bash", tool_input: { command: "echo hi" } }));
  await allow("codex");
  await until(15, "the hook's answer", () => p.exitCode !== null);
  ok(out.includes('"allow"'), what);
}

try {
  await open();
  if (win) {
    await main.keyboard.press("Escape");
    await invoke(main, "claude_connect"); await invoke(main, "agent_connect", { tool: "opencode" }); await invoke(main, "codex_connect");
  } else {
    for (let i = 0; i < 4; i++) { ui("key", 124); await sleep(1500); }
    shot("tour"); await press("Connect Claude Code", 15); await sleep(3000); ui("key", 53); await close();
    for (const k of ["agents.opencode", "agents.codex", "tour.done"]) run("sqlite3", [join(data, "aru.db"), `insert or replace into settings(key,value) values('${k}','1')`]);
    await open();
  }
  const files = [join(H, ".claude/settings.json"), join(H, ".codex/hooks.json")], was = files.map((f) => readFileSync(f, "utf8"));
  ok(was.every((t) => t.includes("--aru")) && was[0].includes("PermissionRequest"), "0.3.46 is connected");
  ok(existsSync(join(data, "agents.token")) && !existsSync(join(data, "agents.key")), "it is an older Aru");
  serve(8401);
  await opencode(8401, "a", "0.3.46 with OpenCode");
  await claude("claude-old", "0.3.46 with Claude Code");
  console.log("--- update");
  if (win) {
    await browser.close();
    console.log("installer:", spawnSync(NEW, ["/S", "/UPDATE"], { stdio: "inherit" }).status);
    await sleep(3000);
  } else {
    await close(); rmSync("/Applications/Aru.app", { recursive: true }); run("cp", ["-R", NEW, "/Applications/"]);
  }
  await open();
  ok(existsSync(join(data, "agents.key")) && readFileSync(join(cfg, "plugins/aru.js"), "utf8").includes("X-Aru-Proof"), "new secret and plugin in place");
  files.forEach((f, i) => ok(readFileSync(f, "utf8") === was[i], `unchanged: ${f}`));
  for (let i = 0; i < 4; i++) bare(i);
  await part("Claude Code, first after it", (w) => claude("claude-first", w));
  await part("Codex's hook, first", codex);
  await opencode(8401, "b", "OpenCode open since before the update");
  serve(8402);
  await opencode(8402, "c", "OpenCode opened after it");
  for (const n of [1, 2, 3]) await part(`Claude Code after it ${n}`, (w) => claude("claude-new" + n, w));
  await part("Codex's hook from 0.3.46", codex);
} catch (e) { ok(false, e.stack); try { shot("stuck"); } catch {} }
console.log(readFileSync(join(data, "aru.log"), "utf8").slice(-2500));
console.log("bad:", bad);
process.exit(bad ? 1 : 0);
