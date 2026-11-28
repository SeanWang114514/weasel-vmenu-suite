# -*- coding: utf-8 -*-
"""列出微信输入法所有配置落盘位置，找「语音输入开关」可能存放的文件。

之前只找到 LocalLow\Tencent\WeType\WeTypeSharedData.pb 里的语音热键段，
改它会被微信输入法重写。这里把三个根目录全扫一遍，按修改时间排序，
并标记小体积文本/二进制候选，方便下一步定位开关字段。
"""
import os, io, time
roots = [
    os.path.expandvars(r"%APPDATA%\Tencent\WeType"),
    os.path.expandvars(r"%LOCALAPPDATA%\Tencent\WeType"),
    os.path.expandvars(r"%USERPROFILE%\AppData\LocalLow\Tencent\WeType"),
    r"C:\ProgramData\Tencent\WeType",
    os.path.expandvars(r"%APPDATA%\Tencent"),
]
rows = []
for root in roots:
    if not os.path.isdir(root):
        rows.append((0, root, "<missing>", 0))
        continue
    for dirpath, dirnames, filenames in os.walk(root):
        for fn in filenames:
            p = os.path.join(dirpath, fn)
            try:
                st = os.stat(p)
            except OSError:
                continue
            rows.append((st.st_mtime, p, "", st.st_size))
rows.sort(reverse=True)
out = []
for mt, p, note, size in rows[:70]:
    ts = time.strftime("%m-%d %H:%M", time.localtime(mt)) if mt else "-"
    out.append("%s %9d %s" % (ts, size, p))
txt = "\n".join(out)
io.open(r"D:\VibeCoding\输入法\wetype_files.txt", "w", encoding="utf-8").write(txt)
print(txt)