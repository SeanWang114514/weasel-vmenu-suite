# -*- coding: utf-8 -*-
import ctypes, time, os, io, wave, array, threading, traceback
import sounddevice as sd
import numpy as np
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join("C:/Users/Administrator/AppData/Local/Temp", "tap.txt")
try:
    user32 = ctypes.windll.user32
    KEYEVENTF_KEYUP = 0x0002
    VK_CTRL, VK_ALT, VK_SPACE = 0xA2, 0xA4, 0x20
    with wave.open(os.path.join(BASE, "shots", "tts-test.wav"), "rb") as w:
        rate = w.getframerate(); n = w.getnframes()
        a = array.array("h"); a.frombytes(w.readframes(n))
    mon = np.array(a, dtype=np.int16).astype(np.float32) / 32768.0
    def key(vk, up=False):
        user32.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)
    levels = []
    def tap():
        try:
            r = sd.rec(int(7*16000), samplerate=16000, channels=1, device=13, dtype="int16")
            sd.wait()
            levels.append(int(np.abs(r).max()))
        except Exception as e:
            levels.append("ERR %r" % (e,))
    size = os.path.getsize(os.path.join(BASE, "voice-overlay.log"))
    th = threading.Thread(target=tap); th.start()
    time.sleep(0.2)
    key(VK_CTRL); time.sleep(0.05); key(VK_ALT); time.sleep(0.05); key(VK_SPACE)
    time.sleep(1.2)
    sd.play(mon, rate, device=37); sd.wait()
    time.sleep(1.2)
    key(VK_SPACE, True); time.sleep(0.05); key(VK_ALT, True); time.sleep(0.05); key(VK_CTRL, True)
    th.join()
    time.sleep(10)
    with io.open(os.path.join(BASE, "voice-overlay.log"), "r", encoding="utf-8", errors="replace") as f:
        f.seek(size); new = f.read()
    res = [ln for ln in new.splitlines() if ln.startswith("result:")]
    mic = [ln for ln in new.splitlines() if "record start (mic=" in ln]
    io.open(OUT, "w", encoding="utf-8").write("tap_peak=%r\nmic=%r\nresult=%r" % (levels, mic, res))
except Exception:
    io.open(OUT, "w", encoding="utf-8").write("EXC\n" + traceback.format_exc())
