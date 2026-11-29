-- 裸打数字编码 → 显示完整常用语（数字常用语）
--
-- 背景：rime_ice 的 speller alphabet 只有字母 + 反引号，裸数字本来进不了组合，
--       常用语里编码为 131 的条目只能 v → f → 131 才能取用。
-- 用户诉求：直接敲 131 就要看到完整常用词（例如 13122500717）并能选择上屏；
--           但数字编码必须打满 3 位才显示常用词，1~2 位不显示
--           （与 vmenu_core.FAV_MIN_KEY = 3 的既定规则一致）。
-- 做法：本处理器排在 speller 之前，只把「有可能成为常用语编码」的数字推进组合：
--   · 输入为空：该数字是某条数字编码常用语的开头 → 进组合；否则放行
--     （2026 这类普通数字第一键就原样进应用，完全不受影响）。
--   · 已在数字组合中：再加一位仍是某编码的开头 → 继续进组合；否则把已输入的数字
--     原样上屏并退出组合（已不可能命中，不必逼用户为了输数字去按空格）。
--   · 数字组合中按回车：一律把已输入的数字原样上屏（一次回车就上屏）。
--   · 数字组合中按字母：先把数字上屏，字母继续走正常拼音流程（不吞键、不重复）。
local core = require("vmenu_core")

local KNoop, KAccepted = 2, 1

local function keycode(key)
  local ok, code = pcall(function() return key.keycode end)
  if ok and type(code) == "number" then return code end
  return -1
end

-- 数字键：主键盘 0x30-0x39；小键盘 0x60-0x69。
-- 注意 Windows 下字母 a~i 的 keycode 也是 0x61~0x69，与小键盘数字完全重合，
-- 必须用 key:repr() 里是否带 "KP" 来区分，否则敲 a 会被当成小键盘 1（曾把这个
-- 当成「按 a 变成数字」的 bug 根因）。
local function is_kp(repr)
  return type(repr) == "string" and repr:match("KP") ~= nil
end

local function digit_of(key, repr)
  local code = keycode(key)
  if code >= 0x30 and code <= 0x39 then return string.char(code) end
  if code >= 0x60 and code <= 0x69 and is_kp(repr) then
    return string.char(0x30 + (code - 0x60))
  end
  return nil
end

-- 数字编码常用语列表（3 秒缓存，避免按键热路径读盘）
local _codes, _at = nil, -100
local TTL = 3
local function digit_codes()
  local now = os.time()
  if _codes and (now - _at) < TTL then return _codes end
  local out = {}
  local ok, favs = pcall(core.read_fav)
  if ok and type(favs) == "table" then
    for i = 1, #favs do
      local it = favs[i] or {}
      local k, w = it.key, it.word
      if type(k) == "string" and k ~= "" and type(w) == "string" and w ~= ""
         and k:match("^%d+$") then
        out[#out + 1] = k
      end
    end
  end
  _codes, _at = out, now
  return out
end

local function is_prefix(s)
  local codes = digit_codes()
  for i = 1, #codes do
    if codes[i]:sub(1, #s) == s then return true end
  end
  return false
end

local function ascii_mode(env)
  local ok, v = pcall(function() return env.engine.context:get_option("ascii_mode") end)
  return (ok and v) and true or false
end

local function flush(env, text)
  pcall(function() env.engine:commit_text(text) end)
  pcall(function() env.engine.context:clear() end)
end

local function processor(key, env)
  if key:release() then return KNoop end
  if key:ctrl() or key:alt() or key:super() then return KNoop end
  if ascii_mode(env) then return KNoop end

  local ctx = env.engine.context
  local cur = ctx.input or ""
  local numeric = (cur ~= "" and cur:match("^%d+$") ~= nil)

  local okr, repr = pcall(function() return key:repr() end)
  repr = okr and tostring(repr) or ""
  local d = digit_of(key, repr)

  if not d then
    if numeric then
      local code = keycode(key)
      if code == 0x0D then
        -- 数字组合中按回车：数字原样上屏（一次回车即上屏）
        flush(env, cur)
        return KAccepted
      elseif code >= 0x21 and code <= 0x7e and not is_kp(repr) then
        -- 数字组合中按字母/标点：先把数字上屏，这个键继续走正常流程
        flush(env, cur)
      end
    end
    return KNoop
  end

  if cur == "" then
    -- 只有「某条数字常用语编码的开头」才进入数字组合
    if is_prefix(d) then
      pcall(function() ctx:push_input(d) end)
      return KAccepted
    end
    return KNoop
  end

  if not numeric then return KNoop end

  local nxt = cur .. d
  if is_prefix(nxt) then
    pcall(function() ctx:push_input(d) end)
    return KAccepted
  end
  -- 已经不可能命中任何常用语编码 → 数字原样上屏，退出组合
  flush(env, nxt)
  return KAccepted
end

return processor
