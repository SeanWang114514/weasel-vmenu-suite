# -*- coding: utf-8 -*-
"""Bring the greeting app forward, then run the physical voice loop against it
and read back what landed in its widget."""
import ctypes, ctypes.wintypes as wt, os, io, subprocess, time, json
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "greet_out.txt")
u = ctypes.windll.user32

# 1) list candidate top-level windows (Notepad / greeting / etc.)
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
found = []
def cb(hwnd, lp):
    if not u.IsWindowVisible(hwnd):
        return True
    cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, cls, 256)
    ttl = ctypes.create_unicode_buffer(512); u.GetWindowTextW(hwnd, ttl, 512)
    pid = wt.DWORD(); u.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    found.append((hwnd, cls.value, ttl.value, pid.value))
    return True
u.EnumWindows(EnumProc(cb), 0)
sel = [f for f in found if "RichEdit" in f[1] or "Notepad" in f[1] or "Notepad" in f[2] or "文本" in f[2]]
io.open(OUT, "w", encoding="utf-8").write(json.dumps([str(x) for x in sel], ensure_ascii=False, indent=1))
print("ok")
