# -*- coding: utf-8 -*-
"""1) 检查 userdb 中是否存过 kaomoji（用户曾选过 → 会被学习）；
2) 列出 kaomoji.dict.yaml 中所有 code=a 的行；
3) 检查 build 目录下的编译产物时间与 8105/kaomoji 源文件时间。"""
import sys, os, glob
sys.stdout.reconfigure(encoding='utf-8')

needles = ['д⊙', '▽⊙', '⊙▂', '⊙０', '(>_<)']

# 1) userdb
udb = r'D:\rime-sandbox\rime_ice.userdb'
for root, dirs, fs in os.walk(udb):
    for f in fs:
        fp = os.path.join(root, f)
        try:
            b = open(fp, 'rb').read()
        except Exception as e:
            print('READ-ERR', fp, e); continue
        hit = [n for n in needles if n.encode('utf-8') in b or n.encode('utf-16-le') in b]
        print(f'USERDB {f} size={len(b)} hits={hit}')

# 2) kaomoji code-a rows
kp = r'D:\rime-sandbox\cn_dicts\kaomoji.dict.yaml'
for i, line in enumerate(open(kp, encoding='utf-8'), 1):
    p = line.rstrip('\r\n').split('\t')
    if len(p) >= 2 and p[1].strip() == 'a':
        print(f'CODE-A line {i}: {line.rstrip()!r}')

# 3) mtimes
for fp in [kp, kp + '.bak-pretrim-3030',
           r'D:\rime-sandbox\cn_dicts\8105.dict.yaml',
           r'D:\rime-sandbox\build\rime_ice.table.bin',
           r'D:\rime-sandbox\build\rime_ice.reverse.bin',
           r'D:\rime-sandbox\build\rime_ice.prism.bin']:
    try:
        st = os.stat(fp)
        import datetime
        print('MTIME', fp, datetime.datetime.fromtimestamp(st.st_mtime), st.st_size)
    except Exception as e:
        print('MTIME-ERR', fp, e)
