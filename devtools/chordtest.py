# -*- coding: utf-8 -*-
"""Does Ctrl+Win currently reach the overlay, or does WeType grab it?
Snapshot windows before/during/after the chord and dump the overlay log tail."""
import ctypes, ctypes.wintypes as wt, os, io, time, json
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "chordtest.txt")
LOG = os.path.join(BASE, "voice-overlay.log")
u = ctypes.windll.user32
KEYUP = 0x0002
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
psapi = ctypes.windll.psapi

def procname(pid):
    h = ctypes.windll.kernel32.OpenProcess(0x1000, False, pid)
    if not h: return "?"
    buf = ctypes.create_unicode_buffer(260); n = wt.DWORD(260)
    ctypes.windll.kernel32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n))
    ctypes.windll.kernel32.CloseHandle(h)
    return os.path.basename(buf.value)

def snapshot():
    out = []
    def cb(h, lp):
        if u.IsWindowVisible(h):
            cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(h, cls, 256)
            ttl = ctypes.create_unicode_buffer(256); u.GetWindowTextW(h, ttl, 256)
            pid = wt.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(pid))
            out.append("%r|%s|%s|%s" % (h, cls.value, procname(pid.value), ttl.value))
        return True
    u.EnumWindows(EnumProc(cb), 0)
    return out

def key(vk, up=False):
    u.keybd_event(vk, 0, KEYUP if up else 0, 0)

res = {}
res["before"] = snapshot()
size = os.path.getsize(LOG)
# hold Ctrl+Win
key(0xA2); time.sleep(0.05); key(0x5B)
time.sleep(2.5)
res["during"] = snapshot()
key(0x5B, True); time.sleep(0.05); key(0xA2, True)
time.sleep(2.0)
res["after"] = snapshot()
with io.open(LOG, "r", encoding="utf-8", errors="replace") as f:
    f.seek(size); new = f.read()
res["log"] = [ln for ln in new.splitlines() if ln.strip()][-20:]
b, d, a = set(res["before"]), set(res["during"]), set(res["after"])
res["new_during"] = sorted(d - b)
res["new_after"] = sorted(a - b)
io.open(OUT, "w", encoding="utf-8").write(json.dumps(res, ensure_ascii=False, indent=1))
print("ok")
