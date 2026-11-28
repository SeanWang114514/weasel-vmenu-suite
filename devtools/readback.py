# -*- coding: utf-8 -*-
"""Read back the text now, and try every text-extraction channel Notepad
exposes so we can prove what landed."""
import ctypes, ctypes.wintypes as wt, os, io, json
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "readback.txt")
u = ctypes.windll.user32
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
res = []
frames = []
def cb(h, lp):
    if u.IsWindowVisible(h):
        cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(h, cls, 256)
        if cls.value == "Notepad":
            frames.append(h)
    return True
u.EnumWindows(EnumProc(cb), 0)
for fr in frames:
    kids = []
    def cb2(h, lp):
        cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(h, cls, 256)
        kids.append((h, cls.value)); return True
    u.EnumChildWindows(fr, EnumProc(cb2), 0)
    for h, cls in kids:
        # WM_GETTEXTLENGTH / WM_GETTEXT
        n = u.SendMessageW(h, 0x000E, 0, 0)
        buf = ctypes.create_unicode_buffer(max(n, 1)+1)
        u.SendMessageW(h, 0x000D, n+1, buf)
        # EM_GETLINE / WM_GETTEXTW via SendMessageTimeout
        res.append("fr=%r child=%r cls=%s len=%d text=%r" % (fr, h, cls, n, buf.value))
io.open(OUT, "w", encoding="utf-8").write(json.dumps(res, ensure_ascii=False, indent=1))
print("ok")
