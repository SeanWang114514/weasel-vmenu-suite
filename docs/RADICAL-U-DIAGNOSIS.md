# 部件拆字（`u` 前缀）诊断报告 — 只读排查，未修改任何文件

环境：Weasel 0.17.4 + librime 1.13.1，用户目录 `D:\rime-sandbox`
方法：读源码 + 读配置 + 读日志 + 对词库做离线统计。**未重建、未重启、未改文件。**

---

## 结论速览

| 问题 | 根因 | 证据强度 |
|---|---|---|
| 「词库缺失」 | **recognizer 正则 `^u[a-z]+$` 与词库编码格式矛盾**：59020 个编码中 **59012 个含撇号**，而正则不接受撇号 | 决定性（可复现） |
| 卡顿 | 多重叠加：`ExpandSearch` BFS + `phrase_first` 缓冲 100 + `reverse_lookup_filter` 逐候选 | 强（代码+日志） |

**一句话**：`u` 前缀的拆字功能在当前配置下**几乎完全不可用**——不是词库缺字，
是**输入通路被正则掐断**。

---

## (a) 根因一：「词库缺失」= recognizer 正则拒绝撇号

### 证据 1：词库编码是「撇号连接」的，不是拼接的

`D:\rime-sandbox\radical_pinyin.dict.yaml`（YAML 头在 92–95 行，数据从 120 行起）：

```
120: 的	bai'shao	40529
121: 一	heng	18584
123: 是	yue'pi	16552
200: 好	nv'zi	3824
346: 明	ri'yue	1508
```

编码格式为 `部件音节'部件音节`。统计全部 132370 行：

```
distinct codes WITH apostrophe: 59012
distinct codes WITHOUT apostrophe: 8
```

**59020 个编码里 59012 个（99.99%）含撇号。**

### 证据 2：recognizer 正则**不允许**撇号

`D:\rime-sandbox\build\rime_ice.schema.yaml:507`：

```yaml
507:     radical_lookup: "^u[a-z]+$"
```

该正则来源 `D:\rime-sandbox\rime_ice.custom.yaml`：

```yaml
  radical_lookup/prefix: u
  "recognizer/patterns/radical_lookup": "^u[a-z]+$"
```

实测（PowerShell `-match`，与 boost::regex 语义一致）：

```
  after [u]        -> recognizer radical_lookup match = False
  after [un]       -> recognizer radical_lookup match = True
  after [unv]      -> recognizer radical_lookup match = True
  after [unv']     -> recognizer radical_lookup match = False   <-- 撇号一敲就断
  after [unv'z]    -> recognizer radical_lookup match = False
  after [unv'zi]   -> recognizer radical_lookup match = False
```

### 证据 3：这个 tag 是**唯一**的通路（源码级）

- `D:\weasel-build\weasel\librime\src\rime\gear\recognizer.cc:39-70` —
  `RecognizerPatterns::GetMatch` 用 `boost::regex_search` 匹配整个 active input，
  要求 `end == input.length()`（第 51 行，必须匹配到串尾），返回 `{v.first, ...}`，
  其中 `v.first` 就是 pattern 名 → **tag 名**。
- `recognizer.cc:96-98` — 匹配成功才 `ctx->PushInput(ch); return kAccepted;`
- `D:\weasel-build\weasel\librime\src\rime\gear\affix_segmentor.cc:38` —
  `if (!segmentation->back().HasTag(tag_)) { ... return true; }`
  **affix_segmentor 只认「已经带上 radical_lookup tag」的段**，它自己不产生 tag。
- `D:\rime-sandbox\build\rime_ice.schema.yaml:487-494` —
  `radical_lookup` 翻译器 `tag: radical_lookup`。

**链条**：`recognizer` 打 tag → `affix_segmentor` 凭 tag 切段 → `table_translator@radical_lookup` 凭 tag 出候选。
撇号让第一步失败 ⇒ 后面两步全部空转 ⇒ **候选为空**。用户看到的「词库缺失」，是这条通路断了。

### 附带发现：`unvzi`（无撇号）同样查不到

`unvzi` 能通过正则，但词库里**没有 `nvzi` 这个编码**：

```
=== What does the INTUITIVE code 'nvzi' (no apostrophe) resolve to? ===
*** NO ENTRY for 'nvzi' ***
*** NO ENTRY for 'riyue' ***
```

所以**两种打法学都出不来**：带撇号被正则挡，不带撇号被词库挡。这解释了为何观感是「词库缺失」。

---

## (b) 具体「够不着」的字符清单（含精确编码）

实测每个字的**唯一/首选**编码，以及该编码能否通过 recognizer：

| 字 | 撇字后完整输入 | recognizer `^u[a-z]+$` |
|---|---|---|
| 好 | `unv'zi` | **False** |
| 明 | `uri'yue` | **False** |
| 江 | `ushui'gong` | **False** |
| 河 | `ushui'ke` | **False** |
| 妈 | `unv'ma` | **False** |
| 爸 | `ufu'ba` | **False** |
| 话 | `uyan'she` | **False** |
| 活 | `ushui'she` | **False** |
| 说 | `uyan'dui` | **False** |
| 语 | `uyan'wu` | **False** |
| 你 | `uren'er` | **False** |
| 时 | `uri'cun` | **False** |
| 会 | `uren'yun` | **False** |
| 能 | `usi'yue'bi'bi` | **False** |
| 国 | `uwei'yu` | **False** |

**全部 15 个都是 False。** 这不是抽样——因为 99.99% 的编码含撇号，**几乎所有多部件字都够不着**。

### 反例：唯一能用的 8 个编码（全是单音节）

```
  line 121:   [一]  code='heng'
  line 5030:  [乙]  code='zhe'
  line 5031:  [乙]  code='yi'
  line 92539: [－]  code='abc'
  line 99675: [辶]  code='zhi'
  line 122984:[冖]  code='wa'
  line 123889:[亅]  code='gou'
  line 132424:[〇]  code='ling'
```

**只有这 8 个字能通过 `u` 打出来**（`uheng`、`uyi`、`uling`…）。

### 另一类问题：编码反直觉（即使修好正则也要知道）

```
  好	nv'zi        (女+子 ✓ 直觉)
  明	ri'yue       (日+月 ✓ 直觉)
  江	shui'gong    (水+工 ✓ 直觉)
  妈	nv'ma        (女+马 ✓ 直觉)
  话	yan'she      (言+舌 — 用户可能猜 yan'hua)
  活	shui'she     (水+舌 — 极反直觉)
  说	yan'dui      (言+兑)
  日	wei'na / kou'na / guo'na ...  (框+笔顺，不是 ri)
  月	tong'heng'heng             (冂+横+横，不是 yue)
```

`92551` 个不同字中，**`69694` 个只有单一编码**（无冗余路径），一旦猜错部件名就完全查不到：

```
distinct chars with entries: 92551
single-code chars: 69694   multi-code chars: 22857
```

---

## (c) 卡顿根因

### 证据 A：卡顿发生在 menu_filter **上游**（日志直接证明）

`D:\rime-sandbox\vmenu-debug.log:4488,4490`：

```
4488: 17:00:13 [vmenu] 候选遍历偏慢 39.0ms (k=9 lim=9 page=0)
4490: 17:00:18 [vmenu] 候选遍历偏慢 29.0ms (k=9 lim=9 page=0)
```

`k=9` 表示 `menu_filter.lua:57` 的早停已生效（只取了 9 条），
**却仍耗时 39ms** ⇒ 时间花在「产出这 9 条」的上游，不是遍历。

翻页时更明显（`vmenu-debug.log:4847-4854`）：`k=360 lim=36 page=9` → 25ms。

### 证据 B：`phrase_first` 每键强制物化 100 条候选

`D:\rime-sandbox\lua\phrase_first.lua:51`：

```lua
M.limit = config:get_int(ns .. "/limit") or 100
```

`phrase_first.lua:58-61`：

```lua
for cand in input:iter() do
  head[#head + 1] = cand
  if #head >= limit then break end
end
```

它在滤镜链**第 6 位**（schema:56），而 `menu_filter` 在第 16 位（schema:66）。
即：**用户只需要 9 条，`phrase_first` 却每键拉 100 条**，把惰性翻译全部物化。

同类还有 `predict_filter.lua:33` — `BUFFER_CAP = 100`；`pin_cand_filter.lua:218` — `#others > 100`。

### 证据 C：`reverse_lookup_filter` 在第 3 位，逐候选对超大词库反查

`D:\weasel-build\weasel\librime\src\rime\gear\reverse_lookup_filter.cc:61-70`：

```cpp
an<Translation> ReverseLookupFilter::Apply(an<Translation> translation, ...) {
  ...
  return New<ReverseLookupFilterTranslation>(translation, this);
}
```

配合 `reverse_lookup_filter.cc:28-34`：

```cpp
an<Candidate> ReverseLookupFilterTranslation::Peek() {
  auto cand = CacheTranslation::Peek();
  if (cand) { filter_->Process(cand); }
  return cand;
}
```

`Process` 里 `rev_dict_->ReverseLookup(phrase->text(), &codes)`（第 79 行）
对 **`rime_ice` 全量词库的反向索引**做一次查表。

**放大效应**：第 3 位的 reverse_lookup 是**逐候选惰性**的，
但第 6 位的 `phrase_first` 强制拉 100 条 ⇒
**每个按键都要对 100 个候选各做一次 rime_ice 反查**。

配置见 `schema:495-498`：

```yaml
495: radical_reverse_lookup:
496:   dictionary: rime_ice
497:   tags:
498:     - radical_lookup
```

### 证据 D：`ExpandSearch` 是**全子树 BFS**（真正的重头）

`radical_lookup` 未设 `enable_completion: false`
（`schema:487-494` 只设了 `enable_user_dict: false`），
而 librime 默认值是 **true** —
`D:\weasel-build\weasel\librime\src\rime\gear\translator_commons.h:175`：

```cpp
  bool enable_completion_ = true;
```

⇒ `table_translator.cc:259-262` 走 `LazyTableTranslation`：

```cpp
  if (enable_completion_) {
    translation = Cached<LazyTableTranslation>(this, code, ...);
```

`LazyTableTranslation` 用 **predictive=true** 查询（`table_translator.cc:196`）：

```cpp
  if (dict_->LookupWords(&more, input_, true, limit_) < limit_) {
```

`dictionary.cc:293-294`：

```cpp
  if (predictive) {
    prism_->ExpandSearch(str_code, &keys, expand_search_limit);
```

`prism.cc` 的 `ExpandSearch` 对 trie 子树做**广度优先遍历**，
枚举所有以该 code 为前缀的 key。用真实词库统计子树规模：

```
prefix   #matching-codes   (ExpandSearch 必须走的子树节点数)
n        4616
nv       1735
r        5398
ri       1349
y        13683
s        20522
sh       16892
ren      3231
mu       4586
```

**敲 `us`/`ush` 就要 BFS 走 2 万条 key。** 这是 39ms 级延迟的主要来源。

---

## (d) 最小修复建议

### 修复 1（必做，恢复功能）：放宽 recognizer 正则接受撇号

`schema:507`（源头 `rime_ice.custom.yaml`）改为：

```yaml
radical_lookup: "^u[a-z']+$"
```

仅加一个 `'`。这直接放开 59012/59020 的编码。
（`affix_segmentor` 用 `prefix: u` 剥前缀，撇号会自然留在 code 段里；
`delimiter: " '"` 已是 rime_ice speller 的分隔符，`schema:877`，无需额外改动。）

**注意**：因为 `recognizer.cc:51` 要求匹配到串尾，正则必须能匹配「以撇号结尾的中间态」，
故用 `[a-z']+` 而不是 `[a-z']*[a-z]` 之类更严的写法。

### 修复 2（性能，收益最大）：给 radical_lookup 关掉 completion

`schema:487-494` 增加一行：

```yaml
radical_lookup:
  dictionary: radical_pinyin
  enable_user_dict: false
  enable_completion: false      # <-- 新增
  prefix: u
  tag: radical_lookup
```

理由：拆字码是**精确码**，不需要前缀补全；关掉后走
`table_translator.cc:263-279` 的 `LookupWords(..., predictive=false)` 分支，
`dictionary.cc:296-299` 用 `prism_->GetValue` **O(1) 精确命中**，彻底绕开 `ExpandSearch` 的 BFS。
这是消除「敲 `us` 走 2 万节点」的关键。

### 修复 3（性能）：把 phrase_first 的窗口从 100 降到一屏

`phrase_first.lua:51` 的默认 100，对「单行 9 个」的日常输入是 11 倍浪费：

```lua
M.limit = config:get_int(ns .. "/limit") or 36   -- 100 -> 36（= 展开态一屏）
```

更彻底的做法：在 `phrase_first.lua:56` 前判断
`if not core.grid_open(ctx) then limit = 9 end`，
让收起态只缓冲 9 条。同样建议把 `predict_filter.lua:33` 的
`BUFFER_CAP = 100` 降到 36。

### 修复 4（可选）：把 reverse_lookup_filter 移到最后

`schema:53` 的 `reverse_lookup_filter@radical_reverse_lookup` 目前在第 3 位，
在 `phrase_first`(6) **之前**，所以 100 条候选每条都付一次 rime_ice 反查。
把它移到链尾（`uniquifier`/`menu_filter` 附近）能让反查次数从 100 降到约 9。
**但它带 `tags: [radical_lookup]`（schema:497-498），只对拆字 tag 生效**；
如果确认它只用于给拆字候选加注音注释，而无其他依赖，也可以直接撤下。

---

## (e) 未能确定的 / 有保留的

1. **未做端到端实测**。任务要求只读诊断，「测量」部分我只能引用
   `vmenu-debug.log` 里**已有的历史记录**（17:00、17:12 等时间戳），
   无法证明这些慢速行**确实**来自 `u` 前缀输入——
   日志里没有记录输入码，且 `menu_filter.lua:75` 的 `DEBUG_CAND` 默认关闭。
   ⇒ 「卡顿在 u 下发生」是从代码推导的，**未经本次直接测量**。
2. **未复现撇号被拒的实际击键过程**。我用 PowerShell `-match` 验证正则语义，
   未实际敲键观察候选窗。理论链条（recognizer→tag→affix→translator）有源码支撑，
   但**没有活体复现**。
3. **`ExpandSearch` 的具体耗时未测**。子树规模（20522 key for `s`）是我对词典的
   离线统计，**不等于**实测 BFS 时间；39ms 与它的定量对应关系是推断。
4. ~~**`lua_menu.lua` 未审**~~ — **已补查，无问题**。
   `lua_menu.lua`（schema:100 的最后一个 translator）与
   `menu_processor.lua`（processor 链首位）中 grep `radical` / `unv` / `prefix`
   **均无匹配**，确认没有任何 Lua 代码拦截或特判 `u` 前缀。
   ⇒ `u` 输入不受 vmenu 扩展干扰，问题纯粹在 schema 配置层。
5. **`grid-settings.txt` 不存在于 `D:\rime-sandbox`**，故
   `_GridCfgCached()`（`RimeWithWeasel.cpp:81-`）退化为默认值
   （`kGridColsCollapsedDefault = 9`，`kGridColsExpandedDefault = 6`，第 54-55 行）。
   注意 **Lua 侧 `grid_limit` 返回 9/36**（`vmenu_core.lua:223-224`），
   而 **C++ 侧默认是 9/6** —— **两边展开态不一致（36 vs 6）**。
   这不会造成「候选丢失」（Lua 只是多发，前端按 6 列排），
   但属于可疑的不一致，**我未能确定它是否有意为之**。
6. **`radical_pinyin.schema.yaml` 未参与本次运行**。它是独立方案
   （`alphabet: "abcdefghijklmnopqrstuvwxyz;"`，第 34 行），
   在 rime_ice 里作为 translator 使用时走的是 **rime_ice 的 speller**
   （`alphabet` 不含 `;`，第 876 行）。所以独立方案里能用的 `;` 编码在沙箱里用不了——
   我未验证是否有字**只能**用 `;` 打出。

---

## 关键文件引用

| 文件 | 行 | 内容 |
|---|---|---|
| `D:\rime-sandbox\build\rime_ice.schema.yaml` | 507 | `radical_lookup: "^u[a-z]+$"` ← **缺撇号** |
| 同上 | 487-494 | `radical_lookup` 翻译器（无 `enable_completion: false`） |
| 同上 | 495-498 | `radical_reverse_lookup` → `dictionary: rime_ice` |
| 同上 | 50-66 | 滤镜链：reverse_lookup(3) … phrase_first(6) … menu_filter(16) |
| 同上 | 877 | `delimiter: " '"` |
| `D:\rime-sandbox\rime_ice.custom.yaml` | — | `radical_lookup/prefix: u` + recognizer 覆盖 |
| `D:\rime-sandbox\radical_pinyin.dict.yaml` | 120,200,346 | 带撇号的编码 `nv'zi` / `ri'yue` |
| `D:\rime-sandbox\lua\phrase_first.lua` | 51, 58-61 | `limit=100` 强制物化 |
| `D:\rime-sandbox\lua\predict_filter.lua` | 33 | `BUFFER_CAP = 100` |
| `D:\rime-sandbox\lua\menu_filter.lua` | 44-88, 57 | `window_of` + 早停 |
| `D:\VibeCoding\输入法\repo\weasel-vmenu\src\lua\vmenu_core.lua` | 130-131, 208-225 | `GRID_COLS=9`、`grid_limit` 返回 9/36 |
| `...\librime\src\rime\gear\recognizer.cc` | 39-70, 96-98 | 正则匹配 → tag |
| `...\librime\src\rime\gear\affix_segmentor.cc` | 38, 55-57 | 依赖已有 tag |
| `...\librime\src\rime\gear\reverse_lookup_filter.cc` | 28-34, 61-70, 79 | 逐候选惰性反查 |
| `...\librime\src\rime\gear\table_translator.cc` | 196, 259-262 | completion → predictive 查询 |
| `...\librime\src\rime\gear\translator_commons.h` | 175 | `enable_completion_ = true` |
| `...\librime\src\rime\dict\dictionary.cc` | 285-329 | `LookupWords` → `ExpandSearch` |
| `...\librime\src\rime\dict\prism.cc` | — | `ExpandSearch` 子树 BFS |
| `...\librime\src\rime\dict\dictionary.h` | 40 | `bool Skip(size_t)` |
| `...\weasel\RimeWithWeasel\RimeWithWeasel.cpp` | 54-55, 81, 1487-1493 | `grid-settings.txt` 默认 9/6 |

---

## 一句话给用户

**拆字不是词库缺字，是 `^u[a-z]+$` 这个正则把带撇号的编码全挡在门外了** ——
59020 个编码里 59012 个含撇号，所以只有「一、乙、辶、亅、〇」等 8 个单音节字能打出来。
改一个字（`^u[a-z']+$`）即可恢复；再加 `enable_completion: false` 可顺带解决卡顿。
