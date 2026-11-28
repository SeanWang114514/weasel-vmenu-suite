# -*- coding: utf-8 -*-
import ctypes, os, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__))
PS1 = os.path.join(HERE, "box_target.ps1")
OUT = os.path.join(HERE, "box_text.txt")
LOGS = [os.path.join(HERE, "voice-overlay.log"),
        r"D:\rime-sandbox\voice-overlay.log"]
def active_log():
    live = [p for p in LOGS if os.path.exists(p)]
    return max(live, key=os.path.getmtime) if live else LOGS[0]
LOG = active_log()
PS = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
SENT = "今天天气真好，我们去公园散步吧"
u32 = ctypes.windll.user32
VK_CTRL, VK_WIN, KEYUP = 0xA2, 0x5B, 0x0002

def log_size():
    try: return os.path.getsize(LOG)
    except OSError: return 0

def new_lines(start):
    try:
        with open(LOG, "r", encoding="utf-8", errors="replace") as f:
            f.seek(start); return f.read().splitlines()
    except OSError: return []

def speak():
    s = ("Add-Type -AssemblyName System.Speech;"
         "$s=New-Object System.Speech.Synthesis.SpeechSynthesizer;"
         "$s.SelectVoice('Microsoft Huihui Desktop');"
         "$s.Rate=-1;$s.Volume=100;"
         "$s.Speak('%s');" % SENT)
    subprocess.run([PS, "-NoProfile", "-Command", s], timeout=90)

def main():
    start = log_size()
    proc = subprocess.Popen([PS, "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", PS1])
    time.sleep(4.0)
    u32.keybd_event(VK_CTRL, 0, 0, 0); time.sleep(0.05)
    u32.keybd_event(VK_WIN, 0, 0, 0);  time.sleep(0.15)
    speak()
    time.sleep(0.3)
    u32.keybd_event(VK_WIN, 0, KEYUP, 0); time.sleep(0.05)
    u32.keybd_event(VK_CTRL, 0, KEYUP, 0)
    proc.wait(timeout=90)
    time.sleep(0.4)
    picked = [l for l in new_lines(start) if any(k in l for k in (
        "record start", "record stop", "result:", "backend=", "reconcile",
        "stream +", "gate held", "toast", "focus target", "fast delete", "abort"))]
    res = [l.split("result: ", 1)[1] for l in picked if "result: " in l]
    res = res[-1] if res else ""
    text = ""
    if os.path.exists(OUT):
        with open(OUT, "r", encoding="utf-8", errors="replace") as f:
            text = f.read()
    norm = lambda s: s.replace(" ", "").replace("，", "").replace("。", "").strip()
    rep = ["SENT        = " + SENT,
           "BOX         = " + text,
           "RESULT      = " + res,
           "BOX==RESULT = " + str(text.strip() == res.strip()),
           "HAS_PHRASE  = " + str("我们去公园散步吧" in text),
           "--- overlay log ---"] + picked
    out = "\n".join(rep)
    with open(os.path.join(HERE, "e2e_box.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    print(out)

if __name__ == "__main__": main()