# -*- coding: utf-8 -*-
"""Real physical e2e with the ORIGINAL hotkey Ctrl+Win while WeChat IME runs."""
import ctypes, ctypes.wintypes as wt, time, os, io, subprocess
BASE = os.path.join('D:/VibeCoding', '\u8f93\u5165\u6cd5')
LOG = os.path.join(BASE, 'voice-overlay.log')
OUT = os.path.join(BASE, 'e2e_win.txt')
SENT = '\u4eca\u5929\u5929\u6c14\u771f\u597d\uff0c\u6211\u4eec\u53bb\u516c\u56ed\u6563\u6b65\u5427'
u = ctypes.windll.user32
KEYUP = 0x0002
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
def key(vk, up=False):
    u.keybd_event(vk, 0, KEYUP if up else 0, 0)
def focus_notepad():
    found = []
    def cb(h, lp):
        if u.IsWindowVisible(h):
            c = ctypes.create_unicode_buffer(64); u.GetClassNameW(h, c, 64)
            if c.value == 'Notepad':
                found.append(h)
        return True
    u.EnumWindows(EnumProc(cb), 0)
    if found:
        u.ShowWindow(found[0], 9); u.SetForegroundWindow(found[0])
        return found[0]
    return 0
ps = ("Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer;"
      "$s.SelectVoice('Microsoft Huihui Desktop');$s.Volume=100;$s.Rate=-1;$s.Speak('%s')" % SENT)
hwnd = focus_notepad()
time.sleep(0.6)
size = os.path.getsize(LOG)
key(0xA2); time.sleep(0.05); key(0x5B)   # Ctrl + Win
time.sleep(0.5)
subprocess.run(['powershell', '-NoProfile', '-Command', ps], capture_output=True)
time.sleep(0.4)
key(0x5B, True); time.sleep(0.05); key(0xA2, True)
time.sleep(14)
with io.open(LOG, 'r', encoding='utf-8', errors='replace') as f:
    f.seek(size); new = f.read()
keep = [ln for ln in new.splitlines()
        if any(k in ln for k in ('record start','record stop','result','backend','reconcile','stream ','gate held','toast','focus target'))]
io.open(OUT, 'w', encoding='utf-8').write('notepad=%s\n' % hwnd + '\n'.join(keep))
print('done', hwnd)