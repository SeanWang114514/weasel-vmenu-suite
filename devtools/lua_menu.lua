-- 输入 v 后的功能菜单：2 剪贴板，3 收藏；Ctrl+` 保留兼容。
local function menu(input)
  if input ~= "v" and input ~= "`" then return end
  -- 第 1 项为提示，因此剪贴板/收藏稳定对应数字 2/3。
  local hint = Candidate("menu_hint", 0, #input, "功能菜单（按 2 或 3）", "快捷入口")
  hint.quality = 1000000
  yield(hint)
  yield(Candidate("menu", 0, #input, "剪贴板", "按 2 进入"))
  yield(Candidate("menu", 0, #input, "收藏", "按 3 进入"))
  yield(Candidate("menu", 0, #input, "原符号输入（继续输入字母）", "按 4 后继续"))
end
return menu
