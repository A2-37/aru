// A stand-in for the running Aru: takes what Aru's hook posts and answers
// permission requests with `decision`, or anything with what `decision` makes
// of it when that's a function. Returns the list it notes them in,
// with where the token is.
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const TOKEN = "a".repeat(40);

export function standInAru(decision) {
  const data = process.platform === "win32" ? process.env.APPDATA : process.platform === "darwin" ? path.join(os.homedir(), "Library/Application Support") : (process.env.XDG_DATA_HOME ?? path.join(os.homedir(), ".local/share"));
  const dir = path.join(data, "dev.aru.app");
  fs.mkdirSync(dir, { recursive: true });
  const token = path.join(dir, "agents.token");
  fs.writeFileSync(token, TOKEN);
  const seen = Object.assign([], { token });
  http
    .createServer((q, s) => {
      let b = "";
      q.on("data", (d) => (b += d));
      q.on("end", () => {
        const ev = JSON.parse(b);
        const event = ev.hook_event_name ?? ev.hookName;
        seen.push({ path: q.url, event, token: q.headers["x-aru-token"] === TOKEN, pid: Number(q.headers["x-aru-pid"]), command: (ev.tool_input ?? ev.toolInput ?? ev.input)?.command });
        if (typeof decision === "function") return s.end(decision(ev, q.url));
        s.end(/^permissionRequest$/i.test(event) ? JSON.stringify(decision) : "");
      });
    })
    .listen(47615, "127.0.0.1");
  return seen;
}
