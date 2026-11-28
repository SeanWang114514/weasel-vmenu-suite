# -*- coding: utf-8 -*-
"""在微信输入法主程序里搜命令行开关，找「打开设置」的入口。

目标：能直接拉起它的设置窗口，进而在 UI 里把语音输入热键改掉/关掉，
这样小狼毫可以继续用 Ctrl+Win 而不与它冲突。
"""
import re, io
paths = [
    r"C:\Program Files\Tencent\WeType\3.0.0.34\wetype_update.exe",
    r"C:\Program Files\Tencent\WeType\3.0.0.34\wetype_server.exe",
    r"C:\Program Files\Tencent\WeType\3.0.0.34\wetype_renderer.exe",
]
pat = re.compile(rb"[\x20-\x7e]{2,40}")
interesting = []
keys = (b"setting", b"config", b"voice", b"hotkey", b"shortcut", b"command", b"param", b"--")
for p in paths:
    try:
        data = open(p, "rb").read()
    except OSError as e:
        interesting.append("OPEN FAIL " + p + " " + str(e))
        continue
    hits = set()
    for m in pat.finditer(data):
        s = m.group(0)
        low = s.lower()
        if low.startswith(b"--") or (b"setting" in low and len(s) < 40):
            hits.add(s.decode("latin-1"))
    interesting.append("== " + p + " (" + str(len(data)) + " bytes)")
    for h in sorted(hits)[:60]:
        interesting.append("   " + h)
io.open(r"D:\VibeCoding\输入法\wetype_args.txt", "w", encoding="utf-8").write("\n".join(interesting))
print("\n".join(interesting)[:4000])