// Runs what Aru wrote into Claude Code's and Codex's settings, the way they
// run it, with a stand-in for Aru that listens in its place.
//
//   node packaging/store/hooks.mjs          each has to reach Aru
//   node packaging/store/hooks.mjs gone     Aru is removed: they have to do
//                                           nothing, quietly
import { spawn } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import net from "node:net";
import { homedir } from "node:os";
import { join } from "node:path";
import { hello, tokenFile } from "../../scripts/agents-smoke/aru.mjs";

const gone = process.argv[2] === "gone";
const read = (...path) => JSON.parse(readFileSync(join(homedir(), ...path), "utf8"));
// Windows keeps what a Store app writes there in the app's own folder.
const secret = () => {
  const packages = join(process.env.LOCALAPPDATA, "Packages");
  const own = readdirSync(packages).filter((d) => /aru/i.test(d)).map((d) => join(packages, d, "LocalCache", "Roaming", "dev.aru.app", "agents.key"));
  return readFileSync(own.find((f) => existsSync(f)) ?? tokenFile(), "utf8").trim();
};
const event = JSON.stringify({ hook_event_name: "PermissionRequest", session_id: "store-check", cwd: "C:\\" });
const answer = '{"stand-in":"allow"}';

const claude = read(".claude", "settings.json");
const hook = claude.hooks.PermissionRequest?.at(-1).hooks[0] ?? claude.hooks.SessionStart.at(-1).hooks[0];
const status = claude.statusLine.command;
const codex = Object.values(read(".codex", "hooks.json").hooks).flat().flatMap((g) => g.hooks).find((h) => h.command.includes("--aru-codex-hook")).command;

// The way it's written for a name with a space in it, which is for PowerShell.
const alias = codex.match(/if exist (\S+)/)[1];
const spaced = `if (Test-Path -LiteralPath '${alias}') { & '${alias}' --aru-codex-hook }`;
const codexRuns = [["cmd.exe", codex], ["powershell.exe", codex], ["powershell.exe", spaced]];

function run(name, start) {
  return new Promise((done) => {
    let heard = "", want;
    const server = net.createServer((s) => {
      s.on("data", (d) => {
        heard += d;
        const word = want ? null : /^GET \/hello [^]*^X-Aru-Nonce: (\w+)\r\n\r\n/m.exec(heard);
        if (word) {
          const hi = hello(secret(), s.remotePort, word[1]);
          want = hi.want;
          s.write(`HTTP/1.1 200 OK\r\n${Object.entries(hi.headers).map(([k, v]) => `${k}: ${v}\r\n`).join("")}\r\n`);
        }
        if (heard.includes("store-check")) s.end(`HTTP/1.1 200 OK\r\nContent-Length: ${answer.length}\r\n\r\n${answer}`);
      });
      s.on("error", () => {});
    });
    server.listen(47615, "127.0.0.1", () => {
      const began = Date.now();
      const child = start();
      let out = "", err = "";
      child.stdout.on("data", (d) => (out += d));
      child.stderr.on("data", (d) => (err += d));
      child.on("error", (e) => (err += e));
      child.stdin.on("error", () => {});
      child.stdin.end(event);
      const late = setTimeout(() => child.kill(), 20000);
      child.on("close", (code) => {
        clearTimeout(late);
        server.close();
        const token = !!want && heard.includes(`X-Aru-Proof: ${want}`);
        console.log(`${name}: exit ${code}, ${Date.now() - began} ms, token ${token}, out ${JSON.stringify(out.slice(0, 80))}, err ${JSON.stringify(err.slice(0, 200))}`);
        done({ code, out, err, token });
      });
    });
  });
}

const direct = () => spawn(hook.command, hook.args, { windowsHide: true });
let bad = 0;
const want = (ok, what) => ok || (console.log(`FAILED: ${what}`), bad++);

console.log("Claude Code:", hook.command, hook.args, "\nstatus line:", status, "\nCodex:", codex);
const c = await run("Claude Code", direct);
if (gone) {
  want(c.code === 0 && !c.out && !c.err, "Claude Code would say that a hook failed");
  for (const [shell, line] of codexRuns) {
    const x = await run(`Codex, ${shell}`, () => spawn(line, { shell, windowsHide: true }));
    want(x.code === 0 && !x.out && !x.err, `Codex would say that a hook failed (${shell})`);
  }
} else {
  want(c.token && c.out === answer && c.code === 0, "Claude Code's hook didn't bring back Aru's answer");
  for (const [shell, line] of codexRuns) {
    const x = await run(`Codex, ${shell}`, () => spawn(line, { shell, windowsHide: true }));
    want(x.token && x.out.includes(answer), `Codex's hook through ${shell}`);
  }
  for (const bash of ["C:\\Program Files\\Git\\bin\\bash.exe"]) {
    const s = await run("status line", () => spawn(bash, ["-c", status], { windowsHide: true }));
    want(s.code === 0 && !s.err, "the status line");
  }
}
process.exit(bad ? 1 : 0);
