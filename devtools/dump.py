# -*- coding: utf-8 -*-
import io, os, json, subprocess
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
src = os.path.join(BASE, "phys_e2e.txt")
txt = io.open(src, encoding="utf-8").read()
# re-emit as utf-8 json so pwsh pipeline cannot mangle it
io.open(os.path.join(BASE, "phys_e2e.json"), "w", encoding="utf-8").write(json.dumps(txt.splitlines(), ensure_ascii=False))
print("ok")
