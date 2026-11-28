# -*- coding: utf-8 -*-
"""Confirm the recognized text really landed in Notepad: read it back from the
process memory via WM_GETTEXT on the frame's child, using the UIA-'caret'
window handle the overlay reported."""
import ctypes, ctypes.wintypes as wt, os, io, json
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "verify_out2.txt")
u = ctypes.windll.user32
out = []
# 1) the handle the overlay used as caret/uia target
for hwnd in (1510258, 1444722):
    cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, cls, 256)
    n = u.SendMessageW(hwnd, 0x000E, 0, 0)
    buf = ctypes.create_unicode_buffer(n+1)
    u.SendMessageW(hwnd, 0x000D, n+1, buf)
    out.append("hwnd=%r cls=%s len=%d text=%r" % (hwnd, cls.value, n, buf.value[-120:]))
io.open(OUT, "w", encoding="utf-8").write(json.dumps(out, ensure_ascii=False, indent=1))
print("ok")
