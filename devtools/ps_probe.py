# -*- coding: utf-8 -*-
import os, io, subprocess, time
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "ps_probe.txt")
ps = ("Add-Type -AssemblyName System.Speech; "
      "$s=New-Object System.Speech.Synthesis.SpeechSynthesizer; "
      "$s.GetInstalledVoices() | ForEach-Object { $_.VoiceInfo.Name + '|' + $_.Enabled }")
r = subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True)
io.open(OUT, "w", encoding="utf-8").write(r.stdout.decode("utf-8", "replace") + "\n--ERR--\n" + r.stderr.decode("utf-8", "replace"))
