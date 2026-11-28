# -*- coding: utf-8 -*-
"""在所有挂载词库中搜索 kaomoji 文本（宽松 needle，避免空格差异），并列出含 code a 的行。"""
import sys, os, glob
sys.stdout.reconfigure(encoding='utf-8')

D = r'D:\rime-sandbox'
needles = ['☉д⊙', '▽⊙)', '⊙▂⊙', '⊙０⊙', '(>_<)', 'Σ<(=']
files = []
for root, dirs, fs in os.walk(D):
    dirs[:] = [x for x in dirs if x not in ('rime_ice.userdb', 'build', 'melt_eng.userdb', 'luna_pinyin.userdb')]
    for f in fs:
        if f.endswith(('.yaml', '.txt', '.dict.yaml')):
            files.append(os.path.join(root, f))

print('scanned files:', len(files))
for fp in files:
    try:
        txt = open(fp, 'rb').read().decode('utf-8', errors='replace')
    except Exception as e:
        print('ERR', fp, e); continue
    for nd in needles:
        if nd in txt:
            # print matching lines
            for i, line in enumerate(txt.split('\n'), 1):
                if nd in line:
                    print(f'{fp}:{i}: {line.strip()!r}')
            break
