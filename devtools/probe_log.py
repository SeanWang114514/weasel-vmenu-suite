# -*- coding: utf-8 -*-
"""打印 vmenu-debug.log 前 130 行（解码），看清 `a` 那次按键前后所有调试行。"""
import sys
sys.stdout.reconfigure(encoding='utf-8')
LOG = r'D:\rime-sandbox\vmenu-debug.log'
data = open(LOG, 'rb').read().decode('utf-8', errors='replace')
lines = data.split('\n')
for i, l in enumerate(lines[:130], 1):
    print(f'{i}: {l}')
