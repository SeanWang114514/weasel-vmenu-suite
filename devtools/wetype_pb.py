# -*- coding: utf-8 -*-
"""Minimal protobuf wire-format dump of WeTypeSharedData.pb."""
import io, os, json
p = r"C:\Users\Administrator\AppData\LocalLow\Tencent\WeType\WeTypeSharedData.pb"
raw = io.open(p, "rb").read()

def rd_varint(b, i):
    r = 0; s = 0
    while True:
        x = b[i]; i += 1
        r |= (x & 0x7F) << s; s += 7
        if not x & 0x80: return r, i

def dump(b, base_off, indent, out, depth=0):
    i = 0
    while i < len(b):
        try:
            key, i = rd_varint(b, i)
        except IndexError:
            out.append(" "*indent + "TRUNC at %d" % (base_off+i)); return
        fn, wt = key >> 3, key & 7
        if wt == 0:
            v, i = rd_varint(b, i)
            out.append(" "*indent + "f%d varint %d (off %d)" % (fn, v, base_off+i))
        elif wt == 2:
            ln, i = rd_varint(b, i)
            sub = b[i:i+ln]; off = i
            i += ln
            txt = None
            try:
                s = sub.decode("utf-8")
                if all(31 < ord(c) < 127 or c in " +" for c in s): txt = s
            except Exception: pass
            out.append(" "*indent + "f%d bytes len=%d (off %d)%s" % (fn, ln, off, (" = %r" % txt) if txt else ""))
            if txt is None and depth < 4:
                dump(sub, off, indent+2, out, depth+1)
        elif wt == 5:
            out.append(" "*indent + "f%d fixed32 %s" % (fn, b[i:i+4].hex())); i += 4
        elif wt == 1:
            out.append(" "*indent + "f%d fixed64 %s" % (fn, b[i:i+8].hex())); i += 8
        else:
            out.append(" "*indent + "f%d wt%d UNKNOWN at %d" % (fn, wt, i)); return

out = []
dump(raw, 0, 0, out)
io.open(r"D:\VibeCoding\输入法\wetype_pb.txt","w",encoding="utf-8").write("\n".join(out))
print("\n".join(out))
