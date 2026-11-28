# -*- coding: utf-8 -*-
"""Full physical loop: TTS to speaker (Realtek, where the mic array is), mic
array records, overlay transcribes."""
import ctypes, time, os, io, subprocess, threading
import sounddevice as sd
import numpy as np

user32 = ctypes.windll.user32
KEYEVENTF_KEYUP = 0x0002
VK_CTRL, VK_ALT, VK_SPACE = 0xA2, 0xA4, 0x20
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "phys_out.txt")
LOG = os.path.join(BASE, "voice-overlay.log")
SENT = "\u4eca\u5929\u5929\u6c14\u771f\u597d\uff0c\u6211\u4eec\u53bb\u516c\u56ed\u6563\u6b65\u5427"

lines = []
def key(vk, up=False):
    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)

def say(text, voice="Microsoft Huihui Desktop"):
    ps = ("Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer;"
          "$s.SelectVoice('%s');$s.Volume=100;$s.Rate=-1;$s.Speak('%s')" % (voice, text))
    subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True)

# 1) check whether the mic array hears the speaker at all
lev = []
def tap(secs, dev):
    try:
        r = sd.rec(int(secs*16000), samplerate=16000, channels=1, device=dev, dtype="int16")
        sd.wait()
        lev.append((dev, int(np.abs(r).max())))
    except Exception as e:
        lev.append((dev, "ERR %r" % (e,)))

for dev in (1, 11, 25, 0):
    th = threading.Thread(target=tap, args=(6.5, dev)); th.start()
    time.sleep(0.3)
    say(SENT)
    th.join()
    lines.append("dev=%d peak=%r" % (dev, lev[-1][1]))

io.open(OUT, "w", encoding="utf-8").write("\n".join(lines))
