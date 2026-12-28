// Real Claude Code asking whatever Aru it is connected to, for the first-run
// checks on Windows and Mac: a stand-in for Anthropic's server on this
// computer makes it ask to run one command. Ends well only if that command
// ran, so only if someone pressed Allow on the notch. No account needed.
// (Linux has more checks like it in scripts/verify/claude.py.)
//
//   node claude.mjs <folder to work in>
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const proj = path.resolve(process.argv[2]);
const made = path.join(proj, "allowed.txt");
fs.mkdirSync(proj, { recursive: true });
fs.rmSync(made, { force: true });

const server = http.createServer((q, s) => {
  let b = "";
  q.on("data", (d) => (b += d));
  q.on("end", () => {
    if (q.method !== "POST" || q.url.includes("count_tokens")) return s.setHeader("content-type", "application/json").end('{"input_tokens":1}');
    const body = JSON.parse(b);
    const ask = body.tools?.some((t) => t.name === "Bash") && !JSON.stringify(body.messages).includes('"tool_result"');
    const [block, delta] = ask
      ? [{ type: "tool_use", id: "toolu_1", name: "Bash", input: {} }, { type: "input_json_delta", partial_json: JSON.stringify({ command: "touch allowed.txt", description: "First run check" }) }]
      : [{ type: "text", text: "" }, { type: "text_delta", text: "Done" }];
    const message = { id: `msg_${Date.now()}`, type: "message", role: "assistant", model: body.model, content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 1, output_tokens: 1 } };
    s.setHeader("content-type", "text/event-stream");
    for (const e of [
      { type: "message_start", message },
      { type: "content_block_start", index: 0, content_block: block },
      { type: "content_block_delta", index: 0, delta },
      { type: "content_block_stop", index: 0 },
      { type: "message_delta", delta: { stop_reason: ask ? "tool_use" : "end_turn", stop_sequence: null }, usage: { output_tokens: 1 } },
      { type: "message_stop" },
    ])
      s.write(`event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`);
    s.end();
  });
});
await new Promise((r) => server.listen(8098, "127.0.0.1", r));

const env = { ...process.env, ANTHROPIC_BASE_URL: "http://127.0.0.1:8098", ANTHROPIC_API_KEY: "stand-in", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1", NO_PROXY: "127.0.0.1" };
for (const k of ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"]) delete env[k];
const child = spawn('claude -p "Tidy up the build"', { cwd: proj, shell: true, env, stdio: ["ignore", "inherit", "inherit"] });
const end = (why) => {
  console.log(why || "Claude Code asked, Allow was pressed, and the command ran");
  process.exit(why ? 1 : 0);
};
setTimeout(() => end("Claude Code didn't finish in 120 s"), 120_000);
child.on("exit", () => end(fs.existsSync(made) ? "" : "the command never ran"));
