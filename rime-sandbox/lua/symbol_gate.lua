-- symbol_gate —— 特殊符号 / 颜文字 / 表情包降权
-- 用户诉求（第三十轮，原话）：
--   「大幅减小如图的符号的权重」
--   「上面的那些,不包含常用的 我需要的是降低特殊符号和表情包」
-- 即：颜文字、杂项符号、emoji 这类词条不要混在正常字词前面，
-- 但**不删、不隐藏**（仍可翻页或输入其编码选中），只把整体位置压到最后。
--
-- 放置位置：滤镜链最后 —— uniquifier 之后、menu_filter 之前。
-- 放在 simplifier@emoji 之后是关键：emoji 候选是 simplifier 产出的，
-- 排在它前面的滤镜根本看不到。
--
-- 做法：对有限窗口做稳定划分（和 phrase_first 同一套迭代器写法）——
--   ① 普通候选保持原顺序；
--   ② 符号/表情候选收起来，等窗口外候选都放完再输出；
--   ③ 窗口不足或候选全为符号时（例如直接输入颜文字编码）原样放行，
--      保证「明确要选符号」时符号照样排在前面。
--
-- 不处理的输入：v 菜单 / ^u 部件拆字 / 非纯小写拼音 —— 直接放行，
-- 避免破坏 v 符号面板（v 模式下符号本来就该排第一）。
-- 不处理的候选：vmenu 的所有类型（类型名首字母 v）、置顶候选（pinned）。

local M = {}

local okcore, core = pcall(require, "vmenu_core")
if not okcore then core = nil end

local DEFAULT_LIMIT = 96

local function is_cjk(cp)
  return (cp >= 0x4E00 and cp <= 0x9FFF)
    or (cp >= 0x3400 and cp <= 0x4DBF)
    or (cp >= 0xF900 and cp <= 0xFAFF)
    or (cp >= 0x20000 and cp <= 0x2FA1F)
end

-- 正文里的正常标点：CJK 标点、全角标点、常见中西文排版符号
local function is_neutral_punct(cp)
  return (cp >= 0x3000 and cp <= 0x303F)
    or (cp >= 0xFF01 and cp <= 0xFF65)
    or (cp >= 0x2010 and cp <= 0x201F)
    or (cp >= 0x2000 and cp <= 0x200F)
    or cp == 0x2026 or cp == 0x00B7 or cp == 0x2022 or cp == 0x00A0
end

-- 拉丁扩展字母（带音调、越南语等）算正常文字，避免误伤
local function is_latin(cp)
  return (cp >= 0x00C0 and cp <= 0x024F)
    or (cp >= 0x1E00 and cp <= 0x1EFF)
end

-- 装饰性码点：箭头 / 数学算符 / 制表符 / 几何图形 / 杂项符号 / 星星 /
-- 假名（含半角） / 变体选择符 / emoji。出现在候选里基本都是颜文字、符号串。
local function is_decor(cp)
  return (cp >= 0x2190 and cp <= 0x21FF)    -- 箭头
    or (cp >= 0x2200 and cp <= 0x23FF)      -- 数学算符 / 制表符
    or (cp >= 0x2460 and cp <= 0x24FF)      -- ①②③
    or (cp >= 0x2500 and cp <= 0x27BF)      -- 制表 / 几何 / 杂项符号 / 装饰
    or (cp >= 0x2B00 and cp <= 0x2BFF)      -- 星形 / 方框
    or (cp >= 0x3040 and cp <= 0x30FF)      -- 平假名 / 片假名
    or (cp >= 0xFE00 and cp <= 0xFE0F)      -- 变体选择符
    or (cp >= 0xFF61 and cp <= 0xFF9F)      -- 半角片假名（颜文字常用 ｡･）
    or (cp >= 0x1F000 and cp <= 0x1FAFF)    -- emoji
    or cp == 0x200D
end

-- 颜文字里高频的 ASCII 装饰字符（成对出现即可判定为符号串）
local ASCII_DECOR = {}
for ch in ("^_~*\\/|<>{}[]`"):gmatch(".") do ASCII_DECOR[ch] = true end

-- 判定「符号串 / 颜文字 / 表情包」
--   ① 含装饰性码点（箭头/数学/制表/几何/杂项/假名/emoji）→ 符号
--   ② 含 >=2 个 ASCII 装饰字符（如 （>_<）、\_(ツ)_/）→ 符号
--   ③ 其余怪符号按数量 / 占比兜底
local function is_symbolish(text)
  if type(text) ~= "string" or text == "" then return false end
  local total, weird, decor, ascii_decor = 0, 0, 0, 0
  for _, cp in utf8.codes(text) do
    total = total + 1
    if cp < 0x7F then
      if ASCII_DECOR[string.char(cp)] then ascii_decor = ascii_decor + 1 end
    elseif is_cjk(cp) or is_neutral_punct(cp) or is_latin(cp) then
      -- 正常文字 / 正常标点：不计
    elseif is_decor(cp) then
      weird = weird + 1
      decor = decor + 1
    else
      weird = weird + 1
    end
  end
  if decor > 0 then return true end           -- 含装饰性码点一律算符号
  if ascii_decor >= 2 then return true end    -- 两个以上 ASCII 装饰字符
  if weird == 0 then return false end
  if total <= 2 then return true end
  if weird >= 2 then return true end
  return weird * 100 >= total * 20
end

local function is_vmenu_type(ty)
  return type(ty) == "string" and #ty > 0 and ty:byte(1) == 118   -- 'v'
end

local function should_skip(cand)
  local ty = cand.type
  if is_vmenu_type(ty) then return true end
  if ty == "pinned" then return true end
  return false
end

function M.init(env)
  local limit = DEFAULT_LIMIT
  local ok = pcall(function()
    local v = env.engine.schema.config:get_int("symbol_gate/limit")
    if type(v) == "number" then limit = v end
  end)
  if not ok then limit = DEFAULT_LIMIT end
  env.symbol_gate_limit = math.max(9, math.min(100, limit))
end

function M.func(input, env)
  local raw = ""
  pcall(function() raw = env.engine.context.input or "" end)

  local skip = raw:match("^[a-z][a-z' ]*$") == nil
  if not skip then
    if raw == "v" or raw:match("^v%d") then
      skip = true                            -- v 菜单
    elseif core and core.mode_of then
      local okm, mode = pcall(core.mode_of, raw)
      if okm and mode then skip = true end  -- v 子模式
    end
  end
  if skip then
    for cand in input:iter() do yield(cand) end
    return
  end

  local limit = env.symbol_gate_limit or DEFAULT_LIMIT
  local it, state, ctrl = input:iter()
  local function next_cand()
    local cand = it(state, ctrl)
    ctrl = cand
    return cand
  end

  local norm, sym = {}, {}
  local scanned = 0
  while (#norm + #sym) < limit and scanned < limit * 2 do
    local cand = next_cand()
    if cand == nil then break end
    scanned = scanned + 1
    local okc, symbolic = pcall(function()
      if should_skip(cand) then return false end
      return is_symbolish(cand.text)
    end)
    if okc and symbolic then
      sym[#sym + 1] = cand
    else
      norm[#norm + 1] = cand
    end
  end

  if #sym == 0 then
    -- 没有需要降权的候选：原样续流（普通打字的常态，零额外开销）
    for i = 1, #norm do yield(norm[i]) end
    for cand in next_cand do yield(cand) end
    return
  end

  for i = 1, #norm do yield(norm[i]) end
  for cand in next_cand do yield(cand) end
  for i = 1, #sym do yield(sym[i]) end
end

return M
