# -*- coding: utf-8 -*-
import io, os, re, json
base = r"C:\Users\Administrator\AppData\LocalLow\Tencent\WeType"
out = []
p = os.path.join(base, "WeTypeSharedData.pb")
raw = io.open(p, "rb").read()
out.append("pb len=%d hex=%s" % (len(raw), raw.hex()))
out.append("pb strings=%r" % (re.findall(rb"[\x20-\x7e]{3,}", raw),))
x = os.path.join(base, "MM_WETYPE_20261017.xlog")
data = io.open(x, "rb").read()
out.append("xlog len=%d" % len(data))
for kw in (b"hotkey", b"HotKey", b"shortcut", b"ShortCut", b"voice_key", b"VoiceKey", b"ctrl+win", b"Ctrl+Win", b"voice_shortcut"):
    idxs = [m.start() for m in re.finditer(re.escape(kw), data)][:6]
    out.append("%s hits=%d" % (kw.decode(), len(idxs)))
    for i in idxs:
        out.append("   ...%r" % data[max(0,i-120):i+160])
io.open(r"D:\VibeCoding\输入法\wetype_cfg.txt","w",encoding="utf-8").write("\n".join(out))
print("ok")
