// A stand-in for the running Aru: takes what Aru's hook posts and answers
// permission requests with `decision`, or anything with what `decision` makes
// of it when that's a function. Returns the list it notes them in,
// with where the token is. Like the real one it first proves who it is
// (agent_line.rs), and `token` in the list says whether the hook did.
import { createHmac } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const TOKEN = "a".repeat(40);

/** Where Aru's hooks look for the secret they share with Aru. */
export function tokenFile() {
  const data = process.platform === "win32" ? process.env.APPDATA : process.platform === "darwin" ? path.join(os.homedir(), "Library/Application Support") : (process.env.XDG_DATA_HOME ?? path.join(os.homedir(), ".local/share"));
  return path.join(data, "dev.aru.app", "agents.key");
}

/** Aru's answer to a hello, and the proof the hook has to send next. */
export function hello(secret, port, theirs) {
  const mine = "b".repeat(32);
  const proof = (side) => createHmac("sha256", secret).update(`${side} ${port} ${theirs} ${mine}`).digest("hex");
  return { headers: { "X-Aru-Nonce": mine, "X-Aru-Proof": proof("aru"), "Content-Length": 0 }, want: proof("hook") };
}

export function standInAru(decision) {
  const token = tokenFile();
  fs.mkdirSync(path.dirname(token), { recursive: true });
  fs.writeFileSync(token, TOKEN);
  const seen = Object.assign([], { token });
  http
    .createServer((q, s) => {
      if (q.url === "/hello") {
        const { headers, want } = hello(TOKEN, q.socket.remotePort, q.headers["x-aru-nonce"]);
        q.socket.want = want;
        return s.writeHead(200, headers).end();
      }
      let b = "";
      q.on("data", (d) => (b += d));
      q.on("end", () => {
        const ev = JSON.parse(b);
        const event = ev.hook_event_name ?? ev.hookName;
        seen.push({ path: q.url, event, token: q.headers["x-aru-proof"] === q.socket.want, pid: Number(q.headers["x-aru-pid"]), command: (ev.tool_input ?? ev.toolInput ?? ev.input)?.command });
        if (typeof decision === "function") return s.end(decision(ev, q.url));
        s.end(/^permissionRequest$/i.test(event) ? JSON.stringify(decision) : "");
      });
    })
    .listen(47615, "127.0.0.1");
  return seen;
}
