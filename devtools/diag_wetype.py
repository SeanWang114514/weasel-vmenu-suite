# -*- coding: utf-8 -*-
"""按住 Ctrl+Win 期间，逐帧记录微信输入法(wetype_*)所有顶层窗口的出现/可见性/位置。

chordtest.py 只在按住 2.5s 时快照一次，会漏掉「先弹后隐」或「延时弹出」的浮层。
这里每 120ms 扫一次，连不可见窗口一起记，直到松键后 3 秒。
"""
import ctypes, ctypes.wintypes as wt, os, io, json, time
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "diag_wetype.txt")
u = ctypes.windll.user32
k32 = ctypes.windll.kernel32
KEYUP = 0x0002
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

def procname(pid):
    h = k32.OpenProcess(0x1000, False, pid)
    if not h:
        return "?"
    buf = ctypes.create_unicode_buffer(260)
    n = wt.DWORD(260)
    k32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n))
    k32.CloseHandle(h)
    return os.path.basename(buf.value)

def snap():
    out = []
    def cb(h, lp):
        pid = wt.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        name = procname(pid.value)
        if "wetype" not in name.lower() and "wechat" not in name.lower():
            return True
        cls = ctypes.create_unicode_buffer(256)
        u.GetClassNameW(h, cls, 256)
        ttl = ctypes.create_unicode_buffer(256)
        u.GetWindowTextW(h, ttl, 256)
        r = wt.RECT()
        u.GetWindowRect(h, ctypes.byref(r))
        out.append({
            "hwnd": h, "pid": pid.value, "proc": name, "cls": cls.value,
            "title": ttl.value, "vis": bool(u.IsWindowVisible(h)),
            "rect": [r.left, r.top, r.right, r.bottom],
        })
        return True
    u.EnumWindows(EnumProc(cb), 0)
    return out

def key(vk, up=False):
    u.keybd_event(vk, 0, KEYUP if up else 0, 0)

frames = []
base = snap()
frames.append({"t": 0.0, "phase": "before", "wins": base})
key(0xA2)
time.sleep(0.05)
key(0x5B)
t0 = time.time()
while time.time() - t0 < 4.0:
    frames.append({"t": round(time.time() - t0, 2), "phase": "hold", "wins": snap()})
    time.sleep(0.12)
key(0x5B, True)
time.sleep(0.05)
key(0xA2, True)
t1 = time.time()
while time.time() - t1 < 3.0:
    frames.append({"t": round(4.0 + time.time() - t1, 2), "phase": "after", "wins": snap()})
    time.sleep(0.12)

base_ids = {w["hwnd"] for w in base}
new = []
seen = set()
for f in frames:
    for w in f["wins"]:
        k = (w["hwnd"], w["vis"], tuple(w["rect"]))
        if w["hwnd"] not in base_ids and k not in seen:
            seen.add(k)
            rec = dict(w)
            rec["t"] = f["t"]
            rec["phase"] = f["phase"]
            new.append(rec)

vis_during = [w for f in frames if f["phase"] != "before" for w in f["wins"] if w["vis"]]
rep = {
    "base_count": len(base),
    "new_windows": new,
    "visible_during": vis_during[:20],
    "frame_count": len(frames),
}
io.open(OUT, "w", encoding="utf-8").write(json.dumps(rep, ensure_ascii=False, indent=1))
print(json.dumps(rep, ensure_ascii=False, indent=1)[:3000])