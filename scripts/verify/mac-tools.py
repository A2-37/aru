"""Uses Snippets, Pin on top and Monitor controls on a real Mac desktop (the
CI runner), the way a person would: real key presses and clicks, on two small
windows of its own (mac-page.swift). Run by .github/workflows/tools-smoke.yml.

    python3 scripts/verify/mac-tools.py <path to aru binary> <screenshot dir>
"""

import ctypes
import ctypes.util
import json
import os
import plistlib
import shutil
import sqlite3
import subprocess
import sys
import tempfile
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
cg.CGDisplayPixelsWide.restype = ctypes.c_size_t
SRC = cg.CGEventSourceCreate(1)
SHIFT, OPTION, COMMAND = 0x20000, 0x80000, 0x100000
KEYS = dict(zip("asdfghjklzxcvbnmqwertyuiop", [0, 1, 2, 3, 5, 4, 38, 40, 37, 6, 7, 8, 9, 11, 45, 46, 12, 13, 14, 15, 17, 16, 32, 34, 31, 35]))
KEYS |= {";": 41, " ": 49}
RETURN, DELETE, ESC, SPACE, SHIFT_KEY = 36, 51, 53, 49, 56


def press(code, down, flags):
    ev = cg.CGEventCreateKeyboardEvent(SRC, code, down)
    cg.CGEventSetFlags(ev, flags)
    cg.CGEventPost(0, ev)
    time.sleep(0.03)


def key(code, flags=0):
    for down in (True, False):
        press(code, down, flags)


def write(text):
    for c in text:
        # A capital the way hands do it: Shift goes down first and up last.
        if c.isupper():
            press(SHIFT_KEY, True, SHIFT)
            key(KEYS[c.lower()], SHIFT)
            time.sleep(0.15)
            press(SHIFT_KEY, False, 0)
        else:
            key(KEYS[c])


def mouse(kind, x, y):
    ev = cg.CGEventCreateMouseEvent(SRC, kind, P(x, y), 0)
    cg.CGEventSetFlags(ev, 0)
    cg.CGEventPost(0, ev)
    time.sleep(0.05)


def click(x, y):
    mouse(5, x, y)
    mouse(1, x, y)
    mouse(2, x, y)


HERE = os.path.dirname(os.path.abspath(__file__))
WORK = tempfile.mkdtemp()


class Page:
    """A window of a small app of its own (an app bundle: Aru lists only apps)."""

    def __init__(self, name, frame):
        inside = os.path.join(WORK, f"{name}.app", "Contents", "MacOS")
        os.makedirs(inside)
        shutil.copy(os.path.join(WORK, "page"), os.path.join(inside, name))
        with open(os.path.join(inside, "..", "Info.plist"), "wb") as f:
            plistlib.dump({"CFBundleExecutable": name, "CFBundleName": name, "CFBundleIdentifier": f"dev.aru.test.{name.lower()}", "CFBundlePackageType": "APPL"}, f)
        self.p = subprocess.Popen([os.path.join(inside, name)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.do("frame " + " ".join(map(str, frame)))

    def do(self, what):
        self.p.stdin.write(what + "\n")
        return self.p.stdout.readline().rstrip("\n")

    def text(self):
        return json.loads(self.do("get"))[0].replace("\u2028", "\n")

    def active(self):
        return self.do("active") == "yes"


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


def pixel(name, x, y):
    """The colour at a point of the screen, from a picture of all of it."""
    bmp = os.path.join(WORK, f"{name}.bmp")
    subprocess.run(["sips", "-s", "format", "bmp", os.path.join(SHOTS, f"{name}.png"), "--out", bmp], capture_output=True)
    d = open(bmp, "rb").read()
    at, w, h, bits = (int.from_bytes(d[a:a + 4], "little", signed=True) for a in (10, 18, 22, 28))
    bits &= 0xFFFF
    scale = w / cg.CGDisplayPixelsWide(cg.CGMainDisplayID())
    px, py = int(x * scale), int(y * scale)
    row = py if h < 0 else h - 1 - py
    o = at + row * ((w * bits + 31) // 32 * 4) + px * bits // 8
    if bits == 32:
        # sips says which byte is which with masks.
        masks = [int.from_bytes(d[a:a + 4], "little") for a in (54, 58, 62)]
        v = int.from_bytes(d[o:o + 4], "little")
        if all(masks):
            return tuple((v & m) // (m & -m) for m in masks)
    return d[o + 2], d[o + 1], d[o]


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


def fresh():
    """An empty page, with the text cursor in it."""
    page.do("set")
    click(500, 450)
    time.sleep(0.5)


def typed(text, want, name):
    fresh()
    write(text)
    ok = wait(lambda: page.text() == want, 6)
    check(name, ok, "" if ok else f"got {page.text()!a}")


PHRASE = "12 Example Street, Flat 4\nSecond floor 🙂 thanks"
ITEMS = json.dumps([{"trigger": ";addr", "text": PHRASE}, {"trigger": ";Q", "text": "loud"}])

subprocess.run(["swiftc", "-O", "-o", os.path.join(WORK, "page"), os.path.join(HERE, "mac-page.swift")], check=True)
aru = start()
stop(aru)
aru = start(snippets_items=ITEMS, snippets_on="1")
page = Page("Page", (200, 200, 600, 400))
try:
    # ---- Snippets
    typed("hi ;addr", "hi " + PHRASE, "a shortcut turns into its text")
    typed("a ;Q b", "a loud b", "with Shift held for its last key")
    typed("plain words", "plain words", "other typing is left alone")
    fresh()
    write(";ax")
    key(DELETE)
    write("ddr")
    check("a mistake put right on the way", wait(lambda: page.text() == PHRASE, 6), ascii(page.text()))
    fresh()
    write(";ad")
    click(500, 450)
    write("dr")
    time.sleep(1.5)
    check("a click in the middle starts over", page.text() == ";addr", ascii(page.text()))
    shot("snippets")
    stop(aru)
    aru = start(snippets_on="0")
    fresh()
    write(";addr")
    time.sleep(1.5)
    check("switched off, nothing happens", page.text() == ";addr", ascii(page.text()))

    # ---- Pin on top, from the command bar
    page.do("set PINNED PAGE")
    click(500, 450)
    time.sleep(0.5)
    key(SPACE, OPTION)
    time.sleep(2)
    write("pin")
    time.sleep(1)
    shot("pin-command")
    key(RETURN)
    time.sleep(4)
    shot("pin-said")
    ok = copy() is None
    check("no copy while the window is in full view", ok, "" if ok else str([w for w in windows() if w[2] < 25]))

    cover = Page("Cover", (100, 150, 800, 550))
    cover.do("set COVER")
    click(120, 500)
    ok = wait(copy, 5)
    time.sleep(0.7)
    at = copy()
    shot("pin-covered")
    check("covered, its copy is on top in the same place", ok and [round(v) for v in at] == [200, 200, 600, 400], str(at))
    corner = pixel("pin-covered", 200.5, 200.5)
    check("its corners are see-through", min(corner) > 120, str(corner))
    page.do("colour red")
    time.sleep(1)
    shot("pin-live")
    r, g, b = pixel("pin-live", 700, 550)
    check("the copy follows what changes", r > 180 and g < 130 and b < 130, f"{r},{g},{b}")

    click(500, 450)
    ok = wait(page.active, 4)
    gone = wait(lambda: copy() is None, 4)
    time.sleep(1.5)
    shot("pin-clicked")
    check("clicking the copy brings the window forward", ok and gone and copy() is None, f"active {ok}, copy {copy()}")

    click(120, 500)
    check("covered again, the copy is back", wait(copy, 5))
    page.do("frame 260 240 560 380")
    ok = wait(lambda: [round(v) for v in copy() or []] == [260, 240, 560, 380], 5)
    time.sleep(1)
    shot("pin-moved")
    check("it moves and resizes with the window", ok, str(copy()))
    page.do("close")
    check("closing the window lets it go", wait(lambda: copy() is None, 5))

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
