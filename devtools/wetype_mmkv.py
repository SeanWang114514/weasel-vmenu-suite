# -*- coding: utf-8 -*-
import io, os, re
base = r"C:\Users\Administrator\AppData\LocalLow\Tencent\WeType"
p = os.path.join(base, "MM_WETYPE.mmap3")
d = io.open(p, "rb").read()
print("len", len(d))
hits = [(m.start(), d[max(0,m.start()-60):m.start()+80]) for m in re.finditer(b"Ctrl", d)][:10]
print("Ctrl hits", len(hits))
for off, ctx in hits:
    print("  @%d %r" % (off, ctx))
for kw in (b"voice", b"Voice", b"shortcut", b"hotkey"):
    print("  ", kw, len(re.findall(re.escape(kw), d)))