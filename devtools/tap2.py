# -*- coding: utf-8 -*-
import os, io, traceback, sys
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "tap_out.txt")
io.open(OUT, "w", encoding="utf-8").write("start\n")
try:
    import sounddevice as sd
    import numpy as np
    io.open(OUT, "a", encoding="utf-8").write("imports ok, default in=%r\n" % (str(sd.query_devices(kind="input"))[:80],))
    r = sd.rec(int(1.0*16000), samplerate=16000, channels=1, device=13, dtype="int16")
    sd.wait()
    io.open(OUT, "a", encoding="utf-8").write("rec ok peak=%d\n" % int(np.abs(r).max()))
except Exception:
    io.open(OUT, "a", encoding="utf-8").write("EXC\n" + traceback.format_exc())
