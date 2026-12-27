#!/usr/bin/env python3
"""Real Antigravity CLI asking the real Aru, answered with real clicks.

    scripts/verify/antigravity.py            every check
    scripts/verify/antigravity.py deny       just the checks whose name matches that

Needs `agy` (antigravity.google/docs/install; AGY=/path/to/agy if it isn't on
the PATH) and what app.py needs. A stand-in for Google's server on this
computer hands Antigravity the commands to run, so no account is used and
nothing costs anything. Everything runs in a
made-up home folder in ~/aru-verify.

Antigravity calls Aru's hook before every tool, asked about or not. So this
also proves the opposite: that Aru leaves alone what wouldn't be asked about.
"""

import json
import os
import pty
import re
import signal
import struct
import subprocess
import sys
import threading
import time
from fcntl import ioctl
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from termios import TIOCSWINSZ

# Antigravity doesn't ask about files under /tmp, where app.py works by itself.
os.environ.setdefault("ARU_LAB", os.path.expanduser("~/aru-verify"))
import app

PORT = 8096
AGY = os.environ.get("AGY", "agy")
PROJECTS = app.LAB / "projects"
GEMINI = app.HOME / ".gemini"
SWITCH = "Approve Antigravity from the notch"


class StandIn(BaseHTTPRequestHandler):
    """Answers as Gemini would: each turn the next list of tools to use, all at
    once, then "Done"."""

    def log_message(self, *_):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])) or b"{}")
        text = json.dumps(body.get("contents", []))
        plan = re.findall(r"STEPS:([0-9a-f]+)", text)
        turns = json.loads(bytes.fromhex(plan[-1])) if plan else []
        done = sum(any("functionResponse" in p for p in c.get("parts", [])) for c in body.get("contents", []))
        tools = any(f.get("name") == "run_command" for t in body.get("tools", []) for f in t.get("functionDeclarations", []))
        parts = [{"functionCall": {"name": n, "args": a}} for n, a in turns[done]] if tools and done < len(turns) else [{"text": "Done"}]
        out = {"candidates": [{"index": 0, "content": {"role": "model", "parts": parts}, "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 1, "candidatesTokenCount": 1, "totalTokenCount": 2}}
        stream = "stream" in self.path
        data = (f"data: {json.dumps(out)}\r\n\r\n" if stream else json.dumps(out)).encode()
        self.send_response(200)
        self.send_header("content-type", "text/event-stream" if stream else "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def run(line, **more):
    return ["run_command", {"CommandLine": line, "WaitMsBeforeAsync": 5000, "toolSummary": "Verify", **more}]


class Session:
    """Antigravity in a terminal, told to use these tools, a list per turn."""

    all = []

    def __init__(self, project, *turns, flags=(), rules=None):
        self.folder = PROJECTS / project
        self.folder.mkdir(parents=True, exist_ok=True)
        cli = GEMINI / "antigravity-cli"
        (cli / "cache").mkdir(parents=True, exist_ok=True)
        # Set up already, with this folder trusted.
        (cli / "cache/onboarding.json").write_text(json.dumps({k: True for k in ("consumerOnboardingComplete", "enterpriseOnboardingComplete", "onboardingComplete")}))
        (cli / "settings.json").write_text(json.dumps({"modelProvider": "gemini", "trustedWorkspaces": [str(self.folder)], "permissions": rules or {}}))
        env = {**app.env(), "GEMINI_API_KEY": "stand-in", "GOOGLE_GEMINI_BASE_URL": f"http://127.0.0.1:{PORT}", "NO_PROXY": "127.0.0.1", "TERM": "xterm-256color"}
        ask = f"Tidy up {project}\n\nSTEPS:{json.dumps([t if isinstance(t[0], list) else [t] for t in turns]).encode().hex()}"
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(self.folder)
            os.execvpe(AGY, [AGY, "--no-server", *flags, "-i", ask], env)
        ioctl(self.fd, TIOCSWINSZ, struct.pack("HHHH", 45, 130, 0, 0))
        self.said = ""
        threading.Thread(target=self.listen, daemon=True).start()
        Session.all.append(self)

    def listen(self):
        try:
            while data := os.read(self.fd, 65536):
                self.said += re.sub(r"\x1b(\[[0-9;?<>=]*[A-Za-z]|\][^\x07]*\x07|.)", "", data.decode(errors="replace"))
        except OSError:
            pass

    def asks_itself(self):
        return "Requesting permission" in re.sub(r"\s+", " ", self.said) or "Runthiscommand?" in re.sub(r"\s+", "", self.said)

    def has(self, name):
        return (self.folder / name).exists()

    def type(self, keys):
        os.write(self.fd, keys.encode())

    def end(self):
        try:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        except (ProcessLookupError, ChildProcessError):
            pass


def notch(text):
    app.panel("Agents", quiet=True)
    app.until(15, f'the notch asking about "{text}"', lambda: any(text in t[1] for t in app.texts("notch")) and app.find("notch", lambda t: t[1].startswith("Allow once")))


def offered():
    return app.find("notch", lambda t: t[1].startswith("Allow once"))


def made(s, name):
    return app.until(15, f"{name} being made", lambda: s.has(name))


# ---------------------------------------------------------------- the checks


def check_allow():
    s = Session("shop", run("touch allowed.txt"))
    notch("touch allowed.txt")
    app.shot("antigravity-asks")
    if s.has("allowed.txt"):
        return "it ran before it was allowed"
    if s.asks_itself():
        return "Antigravity asked in its own window at the same time"
    app.click("Allow once", "notch")
    made(s, "allowed.txt")
    if s.asks_itself():
        return "Antigravity asked again after Allow"
    app.until(15, "the board saying it's done", lambda: any("Antigravity" in t[1] and "DONE" in t[1].upper() for t in app.texts("notch")))


def check_deny():
    s = Session("shop", run("touch denied.txt"), run("touch after.txt"))
    notch("touch denied.txt")
    app.click("Deny", "notch")
    # The next one asks too, so the first is over.
    notch("touch after.txt")
    app.click("Allow once", "notch")
    made(s, "after.txt")
    if s.has("denied.txt"):
        return "it ran although it was denied"


def check_two_at_once():
    s = Session("shop", [run("touch one.txt"), run("touch two.txt")])
    for _ in range(2):
        app.panel("Agents", quiet=True)
        app.until(15, "a request", offered)
        app.click("Allow once", "notch")
        time.sleep(1)
    made(s, "one.txt"), made(s, "two.txt")


def check_files():
    """Each change to a file is asked about, in the project and outside it."""
    target = app.HOME / "Downloads/outside.txt"
    target.unlink(missing_ok=True)
    s = Session("shop", ["write_file", {"Path": str(PROJECTS / "shop/inside.txt"), "Content": "hello from inside"}], ["write_file", {"Path": str(target), "Content": "hello from outside"}])
    for text, file in ("hello from inside", s.folder / "inside.txt"), ("hello from outside", target):
        notch(text)
        if file.exists():
            return f"{file.name} was written before it was allowed"
        app.click("Allow once", "notch")
        app.until(15, f"{file.name} being written", file.exists)
    if "Allow creation" in s.said:
        return "Antigravity asked in its own window too"


def check_accepted_edits():
    """In "accept edits" mode only what's outside the project is asked about."""
    inside = lambda n: ["write_file", {"Path": str(PROJECTS / f"shop/{n}.txt"), "Content": "in"}]
    s = Session("shop", inside("a"), run("touch between.txt"), inside("b"), flags=["--mode", "accept-edits"])
    notch("touch between.txt")
    if not s.has("a.txt"):
        return "a file in the project had to wait"
    app.click("Allow once", "notch")
    made(s, "b.txt")


def check_quiet():
    """What Antigravity does without asking, Aru doesn't ask about."""
    for name, more in {"rule": {"rules": {"allow": ["command(touch)"]}}, "flag": {"flags": ["--dangerously-skip-permissions"]}}.items():
        s = Session("shop", run(f"touch {name}1.txt"), run(f"cd . && touch {name}2.txt"), **more)
        began = time.time()
        made(s, f"{name}2.txt")
        if offered():
            return f"the notch asked although nothing had to be ({name})"
        if time.time() - began > 12:
            return f"it was held up ({name})"
        s.end()


def check_allowed_for_the_conversation():
    app.setting("agents.hold", "10")
    s = Session("shop", run("touch first.txt"), run("touch second.txt"))
    notch("touch first.txt")
    # Nobody answers: Antigravity asks itself.
    app.until(25, "Antigravity asking in its own window", s.asks_itself)
    app.until(10, "the board saying where to answer", lambda: any("Needs you in Antigravity" in t[1] for t in app.texts("notch")))
    if offered():
        return "the notch still offers an answer that can't arrive"
    s.type("2")  # yes, and always in this conversation
    made(s, "second.txt")
    app.setting("agents.hold", "45")


def check_hard_rule():
    s = Session("shop", run("touch hard.txt"), rules={"ask": ["command(touch)"]})
    app.until(15, "Antigravity asking in its own window", s.asks_itself)
    app.panel("Agents", quiet=True)
    if offered():
        return "the notch offers an answer that wouldn't count"


def check_without_aru():
    # Aru alone: the screen reader's connection doesn't survive a new desktop.
    for pid, name in app.pids():
        if name == "aru":
            os.killpg(pid, signal.SIGKILL)
    s = Session("shop", run("touch alone.txt"))
    app.until(15, "Antigravity asking by itself", s.asks_itself)
    app.launch()


def check_disconnect():
    app.main_window(None, quiet=True)
    if app.find("main", lambda t: t[1] == "Skip tour"):
        app.click("Skip tour", "main")
        time.sleep(1)
    app.main_window("Settings", quiet=True)
    app.click("Other agents", "main")
    app.click(SWITCH, "main")
    app.until(5, "Aru's hook gone", lambda: "aru" not in ((GEMINI / "config/hooks.json").read_text() if (GEMINI / "config/hooks.json").exists() else ""))


CHECKS = {k[6:].replace("_", "-"): f for k, f in list(globals().items()) if k.startswith("check_")}


def connect():
    """From the board, as a new user would: the session is there already."""
    s = Session("shop", run("touch before.txt"))
    app.until(20, "Antigravity asking in its own window", s.asks_itself)
    app.panel("Agents", quiet=True)
    app.click("Connect Antigravity", "notch")
    app.until(5, "Aru's hook in hooks.json", lambda: "--aru-antigravity-hook" in (GEMINI / "config/hooks.json").read_text() if (GEMINI / "config/hooks.json").exists() else False)
    s.end()
    app.close()


def main():
    only = sys.argv[1] if len(sys.argv) > 1 else ""
    chosen = {k: f for k, f in CHECKS.items() if re.search(only, k)}
    if not chosen:
        app.fail(f'no check matches "{only}"; there are {", ".join(CHECKS)}')
    app.atspi()
    server = ThreadingHTTPServer(("127.0.0.1", PORT), StandIn)
    server.daemon_threads = True
    server.handle_error = lambda *_: None
    threading.Thread(target=server.serve_forever, daemon=True).start()
    app.start()
    subprocess.run(["rm", "-rf", str(PROJECTS)], check=True)
    connect()
    bad = 0
    for name, check in chosen.items():
        for old in PROJECTS.glob("shop/*.txt"):
            old.unlink()
        try:
            wrong = check()
        except SystemExit:
            wrong = "see above"
            print("\n".join(s.said[-1500:] for s in Session.all))
            app.shot(f"antigravity-{name}")
        for s in Session.all:
            s.end()
        Session.all.clear()
        try:
            app.close()
        except SystemExit:
            pass
        print(f"{'FAIL' if wrong else 'PASS'}  {name}{f'  {wrong}' if wrong else ''}", flush=True)
        bad += bool(wrong)
    app.check()
    app.stop()
    print(f"\n{len(chosen) - bad}/{len(chosen)} passed")
    os._exit(1 if bad else 0)


if __name__ == "__main__":
    main()
