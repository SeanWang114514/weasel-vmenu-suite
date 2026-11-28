# -*- coding: utf-8 -*-
# 列出 vmenu-debug.log 中所有 input=a 的「本页」行 + 其前后各3行上下文
import sys, io, os
sys.stdout.reconfigure(encoding='utf-8')

LOG = r"D:\rime-sandbox\vmenu-debug.log"
data = open(LOG, 'rb').read()
lines = data.decode('utf-8', errors='replace').splitlines()
print(f"total lines: {len(lines)}")

# 找到所有 本页 行号
hits = [i for i, l in enumerate(lines) if '本页' in l]
print(f"本页 lines: {len(hits)}")

def ctx(i, before=3, after=2):
    for j in range(max(0, i - before), min(len(lines), i + after + 1)):
        mark = '>>>' if j == i else '   '
        print(f"{mark}{j+1}: {lines[j][:300]}")
    print('-' * 60)

shown = 0
for h in hits:
    seg = lines[h]
    # 判定该行是否 input a: 行内含 "输入 a" 或 "code=a" 或 "input=a"
    if ('输入 a ' in seg) or ('输入 a' in seg and '输入 ai' not in seg) or ('code=a' in seg) or ('[a]' in seg[:40]):
        ctx(h)
        shown += 1
print(f"matched a-page lines: {shown}")

# 另外：最后 40 行原文（看看最近一次打字上下文）
print("=== tail 40 ===")
for l in lines[-40:]:
    print(l[:300])
