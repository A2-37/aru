import ctypes, ctypes.util, sys, time
cg = ctypes.cdll.LoadLibrary(ctypes.util.find_library("CoreGraphics"))
class P(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]
cg.CGMainDisplayID.restype = ctypes.c_uint32
cg.CGDisplayPixelsWide.restype = ctypes.c_size_t
cg.CGDisplayPixelsHigh.restype = ctypes.c_size_t
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, P, ctypes.c_uint32]
cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
cg.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
cg.CGEventSetFlags.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
cg.CGEventKeyboardSetUnicodeString.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_wchar_p]
W = cg.CGDisplayPixelsWide(cg.CGMainDisplayID())
def post(ev): cg.CGEventPost(0, ev)
def move(x, y):
    for i in range(6):
        post(cg.CGEventCreateMouseEvent(None, 5, P(x + i, y), 0)); time.sleep(0.06)
def click(x, y):
    move(x, y)
    post(cg.CGEventCreateMouseEvent(None, 1, P(x, y), 0)); time.sleep(0.05)
    post(cg.CGEventCreateMouseEvent(None, 2, P(x, y), 0))
def key(code, flags=0):
    for down in (True, False):
        ev = cg.CGEventCreateKeyboardEvent(None, code, down)
        cg.CGEventSetFlags(ev, flags); post(ev); time.sleep(0.05)
def type_(s):
    for ch in s:
        for down in (True, False):
            ev = cg.CGEventCreateKeyboardEvent(None, 0, down)
            cg.CGEventKeyboardSetUnicodeString(ev, 1, ch); post(ev); time.sleep(0.03)
a = sys.argv[1:]
if a[0] == "move": move(float(a[1]) * W, float(a[2]))
elif a[0] == "click": click(float(a[1]) * W if float(a[1]) <= 1 else float(a[1]), float(a[2]))
elif a[0] == "key": key(int(a[1]), int(a[2], 16) if len(a) > 2 else 0)
elif a[0] == "type": type_(" ".join(a[1:]))
elif a[0] == "size": print(W, cg.CGDisplayPixelsHigh(cg.CGMainDisplayID()))
