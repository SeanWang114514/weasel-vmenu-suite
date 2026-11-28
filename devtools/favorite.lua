-- v3 + 前缀：从 favorites.dict.yaml 中查找单行收藏。
local function favorite(input)
  if not input:match("^v3") then return end
  local query = input:sub(3):lower()
  if #query < 3 then
    yield(Candidate("favorite_hint", 0, #input, "请输入收藏开头至少 3 个字符", "收藏"))
    return
  end
  local path = rime_api.get_user_data_dir() .. "/cn_dicts/favorites.dict.yaml"
  local f = io.open(path, "r")
  if not f then
    yield(Candidate("favorite_hint", 0, #input, "还没有收藏，请先在词库管理器中添加", "收藏"))
    return
  end
  local found = 0
  -- 占据第 1 项，让收藏正文稳定显示为第 2 项，可直接按数字 2 上屏。
  yield(Candidate("favorite_hint", 0, #input, "收藏匹配：按 2 上屏", "收藏"))
  for line in f:lines() do
    local word, key = line:match("^([^\t]+)\t([^\t]+)")
    if word and key and key:lower():sub(1, #query) == query then
      found = found + 1
      yield(Candidate("favorite", 0, #input, word, "收藏 " .. key))
    end
  end
  f:close()
  if found == 0 then yield(Candidate("favorite_hint", 0, #input, "没有匹配的收藏", "收藏")) end
end
return favorite
