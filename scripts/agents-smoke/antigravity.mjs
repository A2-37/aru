// Real Antigravity CLI, Aru's real hook: a stand-in for Google's server makes
// it run one command and change one file, and a stand-in for the running Aru
// answers, deciding with Aru's own code whether there is anything to ask.
// Proves that on this system Antigravity can start the hook command Aru
// writes, that Aru can read what Antigravity keeps about the conversation,
// and that Antigravity obeys. No account needed.
//
//   ARU_SMOKE_TEST=<Aru's test program> node antigravity.mjs <hooks.json> <lab folder> <allow|deny|rule>
//
// "rule": the command is allowed already, so Aru has to stay quiet about it.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { standInAru } from "./aru.mjs";

const [hooksFile, lab, answer] = process.argv.slice(2);
const home = path.join(lab, "agy-home");
const proj = path.join(lab, "proj");
const cli = path.join(home, ".gemini", "antigravity-cli");
const [made, written] = ["made", "written.txt"].map((f) => path.join(proj, f));
fs.rmSync(lab, { recursive: true, force: true });
for (const d of [path.join(cli, "cache"), path.join(home, ".gemini", "config"), proj]) fs.mkdirSync(d, { recursive: true });
fs.copyFileSync(hooksFile, path.join(home, ".gemini", "config", "hooks.json"));
fs.writeFileSync(path.join(cli, "cache", "onboarding.json"), JSON.stringify({ consumerOnboardingComplete: true, enterpriseOnboardingComplete: true, onboardingComplete: true }));
// The same in every shell.
const command = "git init -q made";
// On Windows, Antigravity 1.6.4 still asks with this rule, and -p refuses what
// it can't ask about. Aru stays quiet there too, so that's all "rule" checks.
const ends = answer === "rule" && process.platform === "win32";
const allow = answer === "rule" ? ["command(git init)"] : [];
fs.writeFileSync(path.join(cli, "settings.json"), JSON.stringify({ modelProvider: "gemini", trustedWorkspaces: [proj], permissions: { allow } }));

process.env.HOME = process.env.USERPROFILE = home;
const shown = [];
const event = path.join(lab, "event.json");
const result = path.join(lab, "shown.json");
const seen = standInAru((ev) => {
  fs.writeFileSync(event, JSON.stringify(ev));
  execFileSync(process.env.ARU_SMOKE_TEST, ["reads_antigravity_event", "--ignored"], { env: { ...process.env, ARU_SMOKE_EVENT: event, ARU_SMOKE_SHOWN: result }, stdio: "ignore" });
  const card = JSON.parse(fs.readFileSync(result, "utf8"));
  shown.push({ tool: ev.toolCall?.name, card });
  if (!card) return "";
  return JSON.stringify(answer === "deny" ? { decision: "deny", reason: "Denied from the Aru notch." } : { decision: "auto_approve" });
});

const calls = [
  { name: "run_command", args: { CommandLine: command, WaitMsBeforeAsync: 5000, toolSummary: "Smoke test" } },
  { name: "write_file", args: { Path: written, Content: "hi" } },
];
http
  .createServer((q, s) => {
    let b = "";
    q.on("data", (d) => (b += d));
    q.on("end", () => {
      const body = JSON.parse(b || "{}");
      const tools = (body.tools ?? []).some((t) => t.functionDeclarations?.some((f) => f.name === "run_command"));
      const done = (body.contents ?? []).filter((c) => c.parts?.some((p) => p.functionResponse)).length;
      const parts = tools && calls[done] ? [{ functionCall: calls[done] }] : [{ text: "DONE" }];
      const out = JSON.stringify({ candidates: [{ index: 0, content: { role: "model", parts }, finishReason: "STOP" }], usageMetadata: { promptTokenCount: 1, candidatesTokenCount: 1, totalTokenCount: 2 } });
      const stream = q.url.includes("stream");
      s.setHeader("content-type", stream ? "text/event-stream" : "application/json");
      s.end(stream ? `data: ${out}\r\n\r\n` : out);
    });
  })
  .listen(8096, "127.0.0.1");

const env = { ...process.env, GEMINI_API_KEY: "stand-in", GOOGLE_GEMINI_BASE_URL: "http://127.0.0.1:8096", NO_PROXY: "127.0.0.1" };
const child = spawn(process.env.AGY ?? "agy", ["--no-server", "-p", "hi"], { cwd: proj, env, stdio: ["ignore", "inherit", "inherit"] });
const timer = setTimeout(() => finish("Antigravity didn't finish in 90 s"), 90_000);
child.on("error", (e) => finish(String(e)));
child.on("exit", () => setTimeout(() => finish(""), 500));

function finish(problem) {
  clearTimeout(timer);
  child.kill();
  console.log(JSON.stringify({ seen, shown }, null, 1));
  const [run, write] = ["run_command", "write_file"].map((t) => shown.find((s) => s.tool === t));
  const wrong =
    problem ||
    (!run && "the hook never reached Aru") ||
    (!seen.every((e) => e.path === "/antigravity" && e.token && e.pid > 0) && "the event arrived incomplete") ||
    (!ends && !write && "nothing about the file reached Aru") ||
    (answer === "rule" && run.card && "Aru would ask about a command that's allowed") ||
    (answer !== "rule" && run.card?.tool_input?.command !== command && "Aru wouldn't show the command") ||
    (!ends && fs.existsSync(made) !== (answer !== "deny") && `Antigravity didn't obey "${answer}" for the command`) ||
    (!ends && !write.card && "Aru wouldn't show the file") ||
    (!ends && fs.existsSync(written) !== (answer !== "deny") && `Antigravity didn't obey "${answer}" for the file`);
  console.log(wrong ? `FAIL ${answer}: ${wrong}` : `PASS ${answer}`);
  process.exit(wrong ? 1 : 0);
}
