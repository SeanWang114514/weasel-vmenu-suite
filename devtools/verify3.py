# -*- coding: utf-8 -*-
"""Locate the Notepad editor control through its frame and dump its text."""
import ctypes, ctypes.wintypes as wt, os, io, json
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "verify_out3.txt")
u = ctypes.windll.user32
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
res = []
def walk(hwnd, depth, path):
    cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, cls, 256)
    n = u.SendMessageW(hwnd, 0x000E, 0, 0)
    txt = ""
    if n > 0:
        buf = ctypes.create_unicode_buffer(n+1)
        u.SendMessageW(hwnd, 0x000D, n+1, buf)
        txt = buf.value
    res.append("%s%r cls=%s len=%d text=%r" % ("  "*depth, hwnd, cls.value, n, txt[-120:]))
    kids = []
    def cb(h, lp):
        kids.append(h); return True
    u.EnumChildWindows(hwnd, EnumProc(cb), 0)
    for k in kids:
        walk(k, depth+1, path+"/"+cls.value)
frames = []
def cb(h, lp):
    if u.IsWindowVisible(h):
        cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(h, cls, 256)
        ttl = ctypes.create_unicode_buffer(512); u.GetWindowTextW(h, ttl, 512)
        if cls.value == "Notepad":
            frames.append(h)
    return True
u.EnumWindows(EnumProc(cb), 0)
for f in frames:
    walk(f, 0, "")
io.open(OUT, "w", encoding="utf-8").write(json.dumps(res, ensure_ascii=False, indent=1))
print("ok")
