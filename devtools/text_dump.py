# -*- coding: utf-8 -*-
"""Read the Notepad edit control's full text (RichEditD2DPT) to verify what the
overlay actually typed."""
import ctypes, ctypes.wintypes as wt, os, io
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "text_dump.txt")
u = ctypes.windll.user32
WM_GETTEXT, WM_GETTEXTLENGTH = 0x000D, 0x000E
res = []
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
def cb(hwnd, lp):
    cls = ctypes.create_unicode_buffer(256)
    u.GetClassNameW(hwnd, cls, 256)
    if cls.value in ("RichEditD2DPT", "Edit", "NotepadTextBox"):
        n = u.SendMessageW(hwnd, WM_GETTEXTLENGTH, 0, 0)
        buf = ctypes.create_unicode_buffer(n + 1)
        u.SendMessageW(hwnd, WM_GETTEXT, n + 1, buf)
        pid = wt.DWORD()
        u.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        res.append("hwnd=%r cls=%s pid=%d len=%d text=%r" % (hwnd, cls.value, pid.value, n, buf.value[-200:]))
    return True
u.EnumWindows(EnumProc(cb), 0)
io.open(OUT, "w", encoding="utf-8").write("\n".join(res) if res else "no edit windows")
print("ok")
