"""Uses Snippets, Pin on top and Monitor controls on a real Mac desktop (the
CI runner), the way a person would: real key presses and clicks, TextEdit to
type in, Finder to cover it. Run by .github/workflows/tools-smoke.yml.

    python3 scripts/verify/mac-tools.py <path to aru binary> <screenshot dir>
"""

import ctypes
import ctypes.util
import json
import os
import sqlite3
import subprocess
import sys
import time

ARU, SHOTS = sys.argv[1], sys.argv[2]
os.makedirs(SHOTS, exist_ok=True)
DATA = os.path.expanduser("~/Library/Application Support/dev.aru.app")

cg = ctypes.cdll.LoadLibrary(ctypes.util.find_library("CoreGraphics"))


class P(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


cg.CGEventSourceCreate.restype = ctypes.c_void_p
cg.CGEventSourceCreate.argtypes = [ctypes.c_int32]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, P, ctypes.c_uint32]
cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
cg.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
cg.CGEventSetFlags.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
SRC = cg.CGEventSourceCreate(1)
SHIFT, OPTION, COMMAND = 0x20000, 0x80000, 0x100000
KEYS = dict(zip("asdfghjklzxcvbnmqwertyuiop", [0, 1, 2, 3, 5, 4, 38, 40, 37, 6, 7, 8, 9, 11, 45, 46, 12, 13, 14, 15, 17, 16, 32, 34, 31, 35]))
KEYS |= {";": 41, " ": 49}
RETURN, DELETE, ESC, SPACE = 36, 51, 53, 49


def key(code, flags=0):
    for down in (True, False):
        ev = cg.CGEventCreateKeyboardEvent(SRC, code, down)
        cg.CGEventSetFlags(ev, flags)
        cg.CGEventPost(0, ev)
        time.sleep(0.03)


def write(text):
    for c in text:
        key(KEYS[c.lower()], SHIFT if c.isupper() else 0)


def mouse(kind, x, y):
    ev = cg.CGEventCreateMouseEvent(SRC, kind, P(x, y), 0)
    cg.CGEventSetFlags(ev, 0)
    cg.CGEventPost(0, ev)
    time.sleep(0.05)


def click(x, y):
    mouse(5, x, y)
    mouse(1, x, y)
    mouse(2, x, y)


def script(text):
    r = subprocess.run(["osascript", "-e", text], capture_output=True, text=True, timeout=60)
    if r.returncode:
        print("  osascript:", r.stderr.strip())
    return r.stdout.rstrip("\n")


WINDOWS_JS = """
ObjC.import('CoreGraphics');
var arr = ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly, 0)), out = [];
for (var i = 0; i < arr.count; i++) {
  var d = ObjC.deepUnwrap(arr.objectAtIndex(i)), b = d.kCGWindowBounds;
  out.push([String(d.kCGWindowOwnerName), String(d.kCGWindowName || ''), d.kCGWindowLayer, b.X, b.Y, b.Width, b.Height]);
}
JSON.stringify(out);
"""


def windows():
    r = subprocess.run(["osascript", "-l", "JavaScript", "-e", WINDOWS_JS], capture_output=True, text=True)
    return json.loads(r.stdout or "[]")


def copy():
    """The pinned window's copy, as [x, y, w, h]."""
    return next((w[3:] for w in windows() if w[0].lower() == "aru" and w[1] == "Aru pin"), None)


def front():
    return subprocess.run(["osascript", "-e", 'tell application "System Events" to name of first process whose frontmost is true'], capture_output=True, text=True).stdout.strip()


def wait(pred, secs):
    end = time.time() + secs
    while time.time() < end:
        if pred():
            return True
        time.sleep(0.2)
    return False


def shot(name):
    subprocess.run(["screencapture", "-x", os.path.join(SHOTS, f"{name}.png")])


results = []


def check(name, ok, detail=""):
    results.append((name, ok))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)


def start(**settings):
    if os.path.exists(os.path.join(DATA, "aru.db")):
        db = sqlite3.connect(os.path.join(DATA, "aru.db"))
        for k, v in settings.items():
            db.execute("INSERT INTO settings(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value", (k.replace("_", "."), v))
        db.commit()
        db.close()
    p = subprocess.Popen([ARU, "--background"])
    time.sleep(12)
    return p


def stop(p):
    p.kill()
    p.wait()
    time.sleep(1)


def paper():
    return script('tell application "TextEdit" to get text of document 1')


def fresh():
    """An empty page, with the text cursor in it."""
    script('tell application "TextEdit"\nactivate\nset text of document 1 to ""\nend tell')
    time.sleep(0.6)


def typed(text, want, name):
    fresh()
    write(text)
    ok = wait(lambda: paper() == want, 6)
    check(name, ok, "" if ok else f"got {paper()!r}")


PHRASE = "12 Example Street, Flat 4\nSecond floor 🙂 thanks"
ITEMS = json.dumps([{"trigger": ";addr", "text": PHRASE}, {"trigger": ";Q", "text": "loud"}])

aru = start()
stop(aru)
aru = start(snippets_items=ITEMS, snippets_on="1")
try:
    # Plain text, no smart quotes or corrections, so what's typed is what's read.
    for k in ("NSAutomaticSpellingCorrectionEnabled", "NSAutomaticTextCompletionEnabled"):
        subprocess.run(["defaults", "write", "-g", k, "-bool", "false"])
    subprocess.run(["defaults", "write", "com.apple.TextEdit", "RichText", "-int", "0"])
    page = "/tmp/aru-pin-me.txt"
    open(page, "w").write("")
    subprocess.run(["open", "-a", "TextEdit", page])
    wait(lambda: "TextEdit" in [w[0] for w in windows()], 30)
    script('tell application "TextEdit" to set bounds of window 1 to {200, 200, 800, 600}')

    # ---- Snippets
    typed("hi ;addr", "hi " + PHRASE.replace("\n", "\u2028"), "a shortcut turns into its text")
    if results[-1][1] is False:
        print("  (as typed:", ascii(paper()), ")")
    typed("a ;Q b", "a loud b", "with Shift held for its last key")
    typed("plain words", "plain words", "other typing is left alone")
    fresh()
    write(";ax")
    key(DELETE)
    write("ddr")
    check("a mistake put right on the way", wait(lambda: paper().startswith("12 Example"), 6), ascii(paper()))
    fresh()
    write(";ad")
    click(500, 450)
    write("dr")
    time.sleep(1.5)
    check("a click in the middle starts over", paper() == ";addr", ascii(paper()))
    shot("snippets")
    stop(aru)
    aru = start(snippets_on="0")
    fresh()
    write(";addr")
    time.sleep(1.5)
    check("switched off, nothing happens", paper() == ";addr", ascii(paper()))

    # ---- Pin on top, from the command bar
    script('tell application "TextEdit"\nactivate\nset text of document 1 to "PINNED PAGE"\nend tell')
    time.sleep(1)
    key(SPACE, OPTION)
    time.sleep(2)
    write("pin")
    time.sleep(1)
    shot("pin-command")
    key(RETURN)
    time.sleep(4)
    shot("pin-said")
    check("no copy while the window is in full view", copy() is None, str(copy()))

    script('tell application "Finder"\nactivate\nopen home\nset bounds of front window to {100, 150, 900, 700}\nend tell')
    ok = wait(copy, 5)
    time.sleep(0.7)
    at = copy()
    shot("pin-covered")
    check("covered, its copy is on top in the same place", ok and [round(v) for v in at] == [200, 200, 600, 400], str(at))
    # Real changes show in the copy: its picture isn't the old one.
    before = open(os.path.join(SHOTS, "pin-covered.png"), "rb").read()
    script('tell application "TextEdit" to set text of document 1 to "CHANGED BEHIND FINDER"')
    time.sleep(1.5)
    shot("pin-live")
    check("the copy follows what changes", before != open(os.path.join(SHOTS, "pin-live.png"), "rb").read())

    click(500, 450)
    ok = wait(lambda: front() == "TextEdit", 4)
    gone = wait(lambda: copy() is None, 4)
    time.sleep(1.5)
    shot("pin-clicked")
    check("clicking the copy brings the window forward", ok and gone and copy() is None, front())

    script('tell application "Finder" to activate')
    check("covered again, the copy is back", wait(copy, 5))
    script('tell application "TextEdit" to set bounds of window 1 to {260, 240, 960, 640}')
    ok = wait(lambda: (copy() or [0])[0] == 260, 4)
    time.sleep(1)
    shot("pin-moved")
    check("it moves and resizes with the window", ok and [round(v) for v in copy()] == [260, 240, 700, 400], str(copy()))
    script('tell application "TextEdit" to close window 1 saving no')
    check("closing the window lets it go", wait(lambda: copy() is None, 5))
    script('tell application "Finder" to close every window')

    # ---- Monitor controls: these machines have no screen that can change
    key(SPACE, OPTION)
    time.sleep(1.5)
    write("monitor controls")
    time.sleep(1)
    key(RETURN)
    time.sleep(4)
    shot("monitor-controls")
    check("Aru is still running", aru.poll() is None)
finally:
    stop(aru)
    log = os.path.join(DATA, "aru.log")
    if os.path.exists(log):
        print("---- aru.log (tail)")
        print("".join(open(log, encoding="utf-8", errors="replace").readlines()[-40:]))

failed = [n for n, ok in results if not ok]
print(f"\n{len(results) - len(failed)}/{len(results)} passed")
sys.exit(1 if failed else 0)
