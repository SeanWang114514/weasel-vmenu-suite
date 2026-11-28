# -*- coding: utf-8 -*-
import sys
sys.stdout.reconfigure(encoding='utf-8')
data = open(r'D:\rime-sandbox\build\rime_ice.table.bin', 'rb').read()
probes = [
    '我们', '工作', '中国',            # common words, must be in table
    'VibeCoding', '王思溜', '骇爪', '甄姬不是假机',  # mydict rows (mtime 9/25 20:47 < build 22:13)
    'Σ<(=⊙▽⊙)"', 'ﾟ(  ☉д⊙)', '(>_<)', '☉д⊙',  # kaomoji
    '锕', '腌', '嗄',                  # code-a single chars
    '栏', '王修翊',
]
for s in probes:
    b = s.encode('utf-8')
    positions = []
    start = 0
    while True:
        i = data.find(b, start)
        if i < 0 or len(positions) >= 3:
            break
        positions.append(i)
        start = i + 1
    print('%-16r -> %s' % (s, positions if positions else 'NOT FOUND'))

# what weight-ish data sits near the kaomoji fragments? show raw tail bytes around 62284002
i = 62284002
print('context:', data[i-64:i+128])
