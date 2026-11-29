-- 数字常用语候选：input 全是数字时，显示完整常用语正文供用户选择
-- 规则：打满 3 位（vmenu_core.FAV_MIN_KEY）才显示常用词；1~2 位只给「数字上屏」
local core = require("vmenu_core")

local MIN_KEY = 3

local function translator(input, seg, env)
  if type(input) ~= "string" or not input:match("^%d+$") then return end
  local ctx = env.engine.context
  local code = ctx.input
  if type(code) ~= "string" or input ~= code then return end

  local function emit(text, comment, q)
    local c = Candidate("numfav", seg.start, seg._end, text, comment or "")
    c.quality = q
    yield(c)
  end

  local shown = 0
  if #input >= MIN_KEY then
    local ok, favs = pcall(core.read_fav)
    if ok and type(favs) == "table" then
      -- 1) 编码完全相同的常用语排第一
      for i = 1, #favs do
        local it = favs[i] or {}
        local w, k = it.word, it.key
        if type(w) == "string" and type(k) == "string" and w ~= "" and k == input then
          emit(w, "常用语 " .. k, 2000000)
          shown = shown + 1
        end
      end
      -- 2) 编码前缀匹配的常用语跟在后面
      for i = 1, #favs do
        local it = favs[i] or {}
        local w, k = it.word, it.key
        if shown < 9 and type(w) == "string" and type(k) == "string" and w ~= ""
           and k ~= input and k:sub(1, #input) == input then
          emit(w, "常用语 " .. k, 1999000 - shown)
          shown = shown + 1
        end
      end
    end
  end

  -- 纯数字原样上屏（空格 / 回车都能取），保证任何时候都有候选可选
  emit(input, "数字上屏", shown > 0 and 1000000 or 2000000)
end

return translator
