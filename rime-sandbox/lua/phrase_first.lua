-- 词组优先（phrase_first）
-- 用户诉求（第二十四轮，原话）：
--   「在输入拼音的时候 首先输入的是词组 就让词组的词优先 单个文字放到后面较靠后」
-- 即：同一串拼音里，先把「词组」整体提到最前面，单字紧随其后、整体后移。
--
-- 实现：对**有限长度的候选窗口**做一次稳定划分（stable partition）——
--   ① 只看前 N 个候选（默认 100，可用 phrase_first/limit 调整），
--      因为候选是惰性产出的，无界扫描会把每次按键拖慢；第 1 页只有 36 个，
--      100 已经足够覆盖「词组排在很后面」的场景；
--   ② 命中「词组」的原顺序整体提前，未命中的保持原顺序紧随其后；
--   ③ 窗口之外的候选原样接在后面（不重复、不丢）。
--
-- 「词组」的判定（三条全中才算）：
--   * 码点数 ≥ 2（单字不参与）；
--   * 不含 ASCII 字母/数字（英文候选如 OK、3D 不参与，避免抢中文单字的位）；
--   * 至少 2 个汉字（CJK 基本区），从而排除标点串（——）与 emoji（emoji 在
--     simplifier@emoji 之后才产生，这里天然看不到，但仍然防御一下）。
--
-- 放置位置：必须排在 predict_filter / pin_cand_filter **之前** ——
--   预测词与用户置顶（收藏）要在重排之后仍然能压到第 1 位，否则会被词组顶走。
--
-- 本滤镜是 long_word_filter 的超集（它只提前 2 个、只到第 4 位），
-- 因此方案里把 long_word_filter 从引擎链上撤掉了，避免重复劳动与互相打架。

local M = {}

local core = require("vmenu_core")

local function is_phrase(cand)
  local text = cand.text
  if type(text) ~= "string" or text == "" then return false end
  -- 含英文字母或数字 → 不是中文词组
  if text:find("[%a%d]") then return false end
  local len = utf8.len(text)
  if not len or len < 2 then return false end
  -- 至少两个汉字：排除标点串、单个生僻符号等
  local cjk = 0
  for p in utf8.codes(text) do
    local cp = utf8.codepoint(text, p)
    if (cp >= 0x4E00 and cp <= 0x9FFF) or (cp >= 0x3400 and cp <= 0x4DBF) then
      cjk = cjk + 1
    end
  end
  return cjk >= 2
end

local function is_single_cjk(cand)
  local text = cand.text
  if type(text) ~= "string" or utf8.len(text) ~= 1 then return false end
  local cp = utf8.codepoint(text)
  return (cp >= 0x4E00 and cp <= 0x9FFF) or (cp >= 0x3400 and cp <= 0x4DBF)
end

local function has_cjk(text)
  if type(text) ~= "string" then return false end
  for p in utf8.codes(text) do
    local cp = utf8.codepoint(text, p)
    if (cp >= 0x4E00 and cp <= 0x9FFF) or (cp >= 0x3400 and cp <= 0x4DBF) then
      return true
    end
  end
  return false
end

local function is_english(cand)
  local text = cand.text
  return type(text) == "string"
    and text:match("^[A-Za-z][A-Za-z0-9 .'+%-%_&/@#()]*$") ~= nil
end

local function is_completion(cand)
  return cand.type == "completion"
end

local function normalize_code(text)
  if type(text) ~= "string" then return "" end
  return text:gsub("[%s']", ""):lower()
end

-- 符号词库同时服务于 v 符号面板和普通候选流。
-- 普通拼音输入时，像 ∫、ι 这类异常数学/希腊符号不应混进候选；
-- v 模式在本滤镜之前直接放行，所以仍可正常输入这些符号。
local function is_bad_symbol_candidate(cand)
  local text = cand.text
  if type(text) ~= "string" or text == "" then return false end
  if not utf8.len(text) then return true end
  if text:find("∫", 1, true) ~= nil then return true end
  for p in utf8.codes(text) do
    local cp = utf8.codepoint(text, p)
    if (cp >= 0x0370 and cp <= 0x03FF)   -- Greek and Coptic（ι 等）
        or (cp >= 0x1F00 and cp <= 0x1FFF) -- Greek Extended
    then
      return true
    end
  end
  return false
end

-- 颜文字 / 符号串（kaomoji、ε ͜゜、ヽ(ヽ `д′)... 等）
-- 用户诉求（第三十轮，原话）：「大幅减小如图的符号的权重」——截图里
-- 「无敌幻影脚！ヽ(ヽ `д′)ヽ`д′)┌┛┌┛★)`з゜)y」压在一堆正常字词前面。
-- 这些词条来自 cn_dicts/kaomoji.dict.yaml（code 极短、权重 0），却被
-- 「词组优先」当成中文词组提到最前。这里把它们判定为「符号串」：
-- 不进 head 参与分层，而是统一收进 sym，最后才输出 —— 仍然可用、仍能被
-- 选中，但排在所有正常候选之后（相当于权重大幅降低）。
local function is_symbolish(cand)
  local text = cand.text
  if type(text) ~= "string" or text == "" then return false end
  local len = utf8.len(text)
  if not len then return true end
  local weird = 0
  for p in utf8.codes(text) do
    local cp = utf8.codepoint(text, p)
    local normal =
      cp < 0x7F                                -- ASCII 字母/数字/标点
      or (cp >= 0x4E00 and cp <= 0x9FFF)       -- CJK 基本区
      or (cp >= 0x3400 and cp <= 0x4DBF)       -- CJK 扩展 A
      or (cp >= 0x3000 and cp <= 0x303F)       -- CJK 标点（，。！？「」等）
      or (cp >= 0xFF01 and cp <= 0xFF5E)       -- 全角 ASCII 变体
      or cp == 0x00B7 or cp == 0x2014 or cp == 0x2026  -- · — …
    if not normal then weird = weird + 1 end
  end
  if weird == 0 then return false end
  if len <= 2 then return true end
  return weird >= 2 or weird * 100 / len >= 20
end

local function is_full_raw_chinese(cand, raw)
  if is_completion(cand) or not has_cjk(cand.text) then return false end
  if cand.start ~= 0 or cand._end ~= #raw then return false end
  local preedit = cand.preedit
  return type(preedit) == "string" and normalize_code(preedit) == normalize_code(raw)
end

local function is_exact_english(cand, raw)
  if type(raw) ~= "string" or not raw:match("^[A-Za-z]+$") then return false end
  local text, preedit = cand.text, cand.preedit
  if is_completion(cand) or not is_english(cand) then return false end
  if type(preedit) ~= "string" then return false end
  return preedit:gsub("[%s']", ""):lower() == raw:lower()
end

-- 拼音首字母简写不能作为精确中文词条命中的证据（如 and → an d）。
local function has_full_syllables(preedit)
  for syllable in preedit:lower():gmatch("[^%s']+") do
    if #syllable == 1 then
      if not ("aoemn"):find(syllable, 1, true) then return false end
    elseif not syllable:find("[aeiouv]") and
        syllable ~= "ng" and syllable ~= "hm" and syllable ~= "hng" then
      return false
    end
  end
  return true
end

function M.init(env)
  local config = env.engine.schema.config
  local ns = (env.name_space or "phrase_first"):gsub("^*", "")
  -- 窗口大小：每次按键最多缓存多少个候选做重排
  env.phrase_limit = config:get_int(ns .. "/limit") or 96
  env.phrase_limit = math.max(9, math.min(100, env.phrase_limit))
end

function M.func(input, env)
  local raw = env.engine.context.input or ""
  if core.mode_of(raw) or raw:match("^[uv]") or not raw:match("^[a-z][a-z' ]*$") then
    for cand in input:iter() do yield(cand) end
    return
  end

  local limit = env.phrase_limit or 96
  local it, state, ctrl = input:iter()
  local function next_cand()
    local cand = it(state, ctrl)
    ctrl = cand
    return cand
  end
  local head = {}
  local sym = {}
  local scanned = 0
  while (#head + #sym) < limit and scanned < limit * 2 do
    local cand = next_cand()
    if cand == nil then break end
    scanned = scanned + 1
    if not is_completion(cand) and not is_bad_symbol_candidate(cand) then
      if is_symbolish(cand) then
        sym[#sym + 1] = cand
      else
        head[#head + 1] = cand
      end
    end
  end

  -- 精确英文保留原有优先级，完整的中文词条（例如 rang → 让）仍优先。
  -- 缩写拼成的整句不是中文词条命中（hello → 合理了哦）；这类候选
  -- 放在精确英文后，仍保留为关闭英文候选时的中文回退。
  local full_chinese = false
  local unsplit = {}
  for i = 1, #head do
    local cand = head[i]
    if is_full_raw_chinese(cand, raw) then
      if is_single_cjk(cand) and cand.preedit == raw and has_full_syllables(raw) then
        unsplit[cand] = true
        full_chinese = true
      elseif cand.type ~= "sentence" and has_full_syllables(cand.preedit) then
        full_chinese = true
      end
    end
  end
  local exact
  for i = 1, #head do
    if is_exact_english(head[i], raw) then
      exact = table.remove(head, i)
      break
    end
  end
  if exact and not full_chinese then
    yield(exact)
    for i = 1, #head do
      if not is_completion(head[i]) and not is_bad_symbol_candidate(head[i]) then
        yield(head[i])
      end
    end
    for cand in next_cand do
      if not is_completion(cand) and not is_bad_symbol_candidate(cand) then
        yield(cand)
      end
    end
    for i = 1, #sym do yield(sym[i]) end
    return
  end
  -- 有完整中文候选时只改变优先级，不丢掉精确英文候选；把它放回普通候选流，
  -- 这样 rang → 让 时中文在前，Range 仍可在后续候选中选择。
  if exact then head[#head + 1] = exact end

  -- 稳定分层：完整匹配的中文候选 → 其它中文词组 → 其它候选 → 其它单字。
  -- 完整匹配的单字与词组保留引擎权重顺序（如 yue → 越、余额），
  -- 避免单字强制前置盖过词组权重；完整匹配仍优先于残缺拼音候选。
  local full_match, phrase, other, single = {}, {}, {}, {}
  for i = 1, #head do
    local cand = head[i]
    if unsplit[cand] then
      -- Keep a complete single syllable ahead of an alternative split.
    elseif (is_single_cjk(cand) or is_phrase(cand)) and is_full_raw_chinese(cand, raw) then
      full_match[#full_match + 1] = cand
    elseif is_phrase(cand) then
      phrase[#phrase + 1] = cand
    elseif is_single_cjk(cand) then
      single[#single + 1] = cand
    else
      other[#other + 1] = cand
    end
  end
  -- 窗口里没有需要分层的中文候选时，原样放行。
  if next(unsplit) == nil and #full_match == 0 and #phrase == 0 and #single == 0 then
    for i = 1, #head do yield(head[i]) end
    for cand in next_cand do
      if not is_completion(cand) and not is_bad_symbol_candidate(cand) then
        yield(cand)
      end
    end
    for i = 1, #sym do yield(sym[i]) end
    return
  end

  -- 诊断：确实发生了「词组被提到单字前面」才记一条（避免每键都写日志）
  if (#phrase > 0 and head[1] and not is_phrase(head[1])) or #full_match > 0 then
    core.debug_log(("[vmenu] 候选分层：窗口 %d、完整匹配 %d 个、其它词组 %d 个、单字 %d 个、符号 %d 个，原首位 <%s>"):format(
      #head, #full_match, #phrase, #single, #sym,
      tostring(head[1] and head[1].text or "")))
  end

  for i = 1, #head do
    if unsplit[head[i]] then yield(head[i]) end
  end
  for i = 1, #full_match do yield(full_match[i]) end
  for i = 1, #phrase do yield(phrase[i]) end
  for i = 1, #other do yield(other[i]) end
  for i = 1, #single do yield(single[i]) end
  -- 窗口之外的候选：使用同一迭代器续流，保持顺序
  for cand in next_cand do
    if not is_completion(cand) and not is_bad_symbol_candidate(cand) then
      yield(cand)
    end
  end
  -- 符号 / 颜文字统一压到最后：可用，但排在所有正常候选之后
  for i = 1, #sym do yield(sym[i]) end
end

return M
