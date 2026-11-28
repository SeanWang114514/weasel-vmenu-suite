# -*- coding: utf-8 -*-
"""Real physical end-to-end: TTS out of the speaker, real mic array in,
live overlay does the recognition and types into the focused window."""
import ctypes, time, os, io, subprocess
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
LOG = os.path.join(BASE, "voice-overlay.log")
OUT = os.path.join(BASE, "phys_e2e.txt")
SENT = "\u4eca\u5929\u5929\u6c14\u771f\u597d\uff0c\u6211\u4eec\u53bb\u516c\u56ed\u6563\u6b65\u5427"

user32 = ctypes.windll.user32
KEYEVENTF_KEYUP = 0x0002
VK_CTRL, VK_ALT, VK_SPACE = 0xA2, 0xA4, 0x20
def key(vk, up=False):
    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)

ps = ("Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer;"
      "$s.SelectVoice('Microsoft Huihui Desktop');$s.Volume=100;$s.Rate=-1;$s.Speak('%s')" % SENT)

size = os.path.getsize(LOG)
key(VK_CTRL); time.sleep(0.05); key(VK_ALT); time.sleep(0.05); key(VK_SPACE)
time.sleep(1.5)
subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True)
time.sleep(1.5)
key(VK_SPACE, True); time.sleep(0.05); key(VK_ALT, True); time.sleep(0.05); key(VK_CTRL, True)
time.sleep(12)
with io.open(LOG, "r", encoding="utf-8", errors="replace") as f:
    f.seek(size); new = f.read()
keep = [ln for ln in new.splitlines()
        if any(k in ln for k in ("record start", "record stop", "result", "backend",
                                 "reconcile", "stream ", "mic ", "toast"))]
io.open(OUT, "w", encoding="utf-8").write("\n".join(keep))
