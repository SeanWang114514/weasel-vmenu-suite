# -*- coding: utf-8 -*-
"""Round-trip-check then patch WeType's shared-data hotkey so Ctrl+Win stops
being grabbed by WeType's voice panel. Backs up the original first."""
import io, os, json, shutil, time
P = r"C:\Users\Administrator\AppData\LocalLow\Tencent\WeType\WeTypeSharedData.pb"
BAK = P + ".bak-voicefix"
raw = io.open(P, "rb").read()

def rd_varint(b, i):
    r = 0; s = 0
    while True:
        x = b[i]; i += 1
        r |= (x & 0x7F) << s; s += 7
        if not x & 0x80: return r, i

def wr_varint(v):
    out = bytearray()
    while True:
        x = v & 0x7F; v >>= 7
        if v: out.append(x | 0x80)
        else: out.append(x); break
    return bytes(out)

# locate f8
i = 0; f8_off = None
while i < len(raw):
    tag_at = i
    key, i = rd_varint(raw, i)
    fn, wt = key >> 3, key & 7
    if wt == 0:
        v, i = rd_varint(raw, i)
    elif wt == 2:
        ln, i = rd_varint(raw, i)
        if fn == 8: f8_off = (tag_at, i, ln)
        i += ln
    else:
        raise SystemExit("unexpected wire type")
tag_at, content_off, ln = f8_off
sub = raw[content_off:content_off+ln]
print("f8 tag at", tag_at, "content at", content_off, "len", ln, "sub", sub.hex())

# rebuild f8 message with a new primary chord
new_chord = b"Ctrl + Alt + F10"
new_sub = bytearray()
new_sub += b"\x08\x01"            # f1 = 1
new_sub += b"\x10\x03"            # f2 = 3
new_sub += b"\x1a" + wr_varint(len(new_chord)) + new_chord
keep = b"Ctrl + Win + Shift"
new_sub += b"\x22" + wr_varint(len(keep)) + keep
new_sub = bytes(new_sub)

prefix = raw[:tag_at]
candidate = prefix + b"\x42" + wr_varint(len(new_sub)) + new_sub
print("old size", len(raw), "new size", len(candidate))

# round-trip sanity: re-dump candidate
def dump(b):
    i = 0; rows = []
    while i < len(b):
        key, i = rd_varint(b, i); fn, wt = key >> 3, key & 7
        if wt == 0:
            v, i = rd_varint(b, i); rows.append((fn, v))
        elif wt == 2:
            ln, i = rd_varint(b, i); rows.append((fn, b[i:i+ln][:20])); i += ln
    return rows
print(json.dumps([(f, (v.hex() if isinstance(v, bytes) else v)) for f, v in dump(candidate)], ensure_ascii=False))

if not os.path.exists(BAK):
    shutil.copy2(P, BAK)
    print("backup ->", BAK)
io.open(P, "wb").write(candidate)
print("written", os.path.getsize(P))
