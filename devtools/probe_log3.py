# -*- coding: utf-8 -*-
import sys
sys.stdout.reconfigure(encoding='utf-8')
LOG = r"D:\rime-sandbox\vmenu-debug.log"
lines = open(LOG, 'rb').read().decode('utf-8', errors='replace').splitlines()
hits = [i for i, l in enumerate(lines) if '本页' in l]
for h in hits:
    print(f"{h+1}: {lines[h][:400]}")
