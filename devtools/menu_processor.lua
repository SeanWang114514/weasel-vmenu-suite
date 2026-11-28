-- 菜单数字选择器：输入 v（或 Ctrl+`）后按 2/3 进入对应功能。
local function processor(key, env)
  local context = env.engine.context
  if not key:release() then
    local repr = key:repr()
    -- 首个 v 必须在 speller 之前截获，否则会被英文翻译器接管。
    if context.input == "" and repr == "v" then
      context:push_input("v")
      return 1
    end
    if context.input ~= "v" and context.input ~= "`" then return 2 end
    if repr == "2" then
      context:clear(); context:push_input("v2"); return 1
    elseif repr == "3" then
      context:clear(); context:push_input("v3"); return 1
    elseif repr == "4" then
      -- 保留雾凇原有 v+字母符号输入：v4 后继续输入原符号编码。
      context:clear(); context:push_input("v4"); return 1
    end
  end
  return 2
end
return processor
