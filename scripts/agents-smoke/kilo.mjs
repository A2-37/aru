// Real Kilo, Aru's real plugin, nothing else: a stand-in model makes Kilo ask
// to run one command, and a stand-in for the running Aru answers it. Proves
// that on this system Kilo keeps its files where Aru looks for them, loads
// the plugin, and obeys. Kilo runs as its editor extensions run it (`kilo
// serve`), because `kilo run` turns every request down by itself. No account
// needed.
//
//   node kilo.mjs <lab folder> <allow|deny>
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { standInAru } from "./aru.mjs";

const [lab, answer] = process.argv.slice(2);
const windows = process.platform === "win32";
const home = path.join(lab, "kilo-home");
const config = path.join(home, ".config", "kilo");
const proj = path.join(lab, "proj");
const made = path.join(proj, "made.txt");
for (const d of [path.join(config, "plugins"), proj]) fs.mkdirSync(d, { recursive: true });
fs.rmSync(made, { force: true });
const lab_model = { npm: "@ai-sdk/openai-compatible", name: "Lab", options: { baseURL: "http://127.0.0.1:8096/v1", apiKey: "x" }, models: { m: { name: "m", tool_call: true, limit: { context: 100000, output: 4000 } } } };
fs.writeFileSync(path.join(config, "kilo.json"), JSON.stringify({ model: "lab/m", small_model: "lab/m", provider: { lab: lab_model }, permission: { bash: "ask" } }));

const seen = standInAru({ reply: answer === "allow" ? "once" : "reject" });
// Filled in as `plugin` in opencode.rs does.
const plugin = fs.readFileSync(new URL("../../src-tauri/src/opencode_plugin.js", import.meta.url), "utf8");
fs.writeFileSync(path.join(config, "plugins", "aru.js"), plugin.replaceAll("ARU_APP", "kilo").replaceAll("ARU_NAME", "Kilo").replace('"ARU_TOKEN_FILE"', JSON.stringify(seen.token)).replace('"ARU_PORT"', "47615"));

const command = windows ? "New-Item -ItemType File -Force made.txt" : "touch made.txt";
let asked = false;
http
  .createServer((q, s) => {
    let b = "";
    q.on("data", (d) => (b += d));
    q.on("end", () => {
      const tool = (JSON.parse(b).tools ?? []).map((t) => t.function.name).find((n) => n === "bash");
      const send = (delta, finish_reason = null) => s.write(`data: ${JSON.stringify({ id: "x", object: "chat.completion.chunk", created: 1, model: "m", choices: [{ index: 0, delta, finish_reason }] })}\n\n`);
      s.setHeader("content-type", "text/event-stream");
      send({ role: "assistant", content: "" });
      if (tool && !asked) {
        asked = true;
        send({ tool_calls: [{ index: 0, id: "call_1", type: "function", function: { name: tool, arguments: JSON.stringify({ command, description: "Smoke test" }) } }] });
        send({}, "tool_calls");
      } else {
        send({ content: "DONE" });
        send({}, "stop");
      }
      s.end("data: [DONE]\n\n");
    });
  })
  .listen(8096, "127.0.0.1");

const env = { ...process.env, HOME: home, USERPROFILE: home };
for (const k of ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"]) delete env[k];
const child = spawn("kilo", ["serve", "--port", "8095"], { cwd: proj, shell: windows, env, stdio: ["ignore", "inherit", "inherit"] });
const timer = setTimeout(() => finish("Kilo didn't finish in 90 s"), 90_000);

const post = async (where, body) => {
  const r = await fetch(`http://127.0.0.1:8095${where}?directory=${encodeURIComponent(proj)}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  if (!r.ok) throw new Error(`${where}: ${r.status} ${await r.text()}`);
  return r.json();
};
let session;
for (let tries = 0; !session; tries++) {
  try {
    session = await post("/session", {});
  } catch (e) {
    if (tries > 60) finish(String(e));
    await new Promise((r) => setTimeout(r, 1000));
  }
}
await post(`/session/${session.id}/message`, { parts: [{ type: "text", text: "hi" }] }).catch((e) => finish(String(e)));
finish("");

function finish(problem) {
  clearTimeout(timer);
  const paths = execFileSync("kilo", ["debug", "paths"], { env, shell: windows, encoding: "utf8" });
  if (windows) spawn("taskkill", ["/pid", String(child.pid), "/t", "/f"]);
  else child.kill();
  console.log(paths, JSON.stringify(seen, null, 1));
  const ask = seen.find((s) => s.event === "PermissionRequest");
  const wrong =
    problem ||
    (!asked && "the model was never offered a shell") ||
    (!ask && "the permission request never reached Aru") ||
    (!(ask.path === "/kilo" && ask.token && ask.pid > 0 && ask.command === command) && "the request arrived incomplete") ||
    (![config, path.join(home, ".local", "share", "kilo")].every((d) => paths.includes(d)) && "Kilo keeps its files somewhere else") ||
    (!fs.existsSync(path.join(home, ".local", "share", "kilo", "kilo.db")) && "no kilo.db") ||
    (fs.existsSync(made) !== (answer === "allow") && `Kilo didn't obey "${answer}"`);
  console.log(wrong ? `FAIL ${answer}: ${wrong}` : `PASS ${answer}`);
  setTimeout(() => process.exit(wrong ? 1 : 0), 500);
}
