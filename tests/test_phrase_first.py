import ctypes
import sys
from pathlib import Path


DLL = Path(sys.argv[1])
LUA = (Path(sys.argv[2]) if len(sys.argv) > 2 else
       Path(__file__).resolve().parents[1] / "rime-sandbox" / "lua" / "phrase_first.lua")


def main():
    lib = ctypes.CDLL(str(DLL))
    lib.luaL_newstate.restype = ctypes.c_void_p
    lib.luaL_openlibs.argtypes = [ctypes.c_void_p]
    lib.luaL_loadstring.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
    lib.lua_pcallk.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int,
                               ctypes.c_int, ctypes.c_ssize_t, ctypes.c_void_p]
    lib.lua_tolstring.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p]
    lib.lua_tolstring.restype = ctypes.c_char_p
    lib.lua_close.argtypes = [ctypes.c_void_p]

    state = lib.luaL_newstate()
    lib.luaL_openlibs(state)
    source = r'''
package.preload.vmenu_core = function()
  return {
    mode_of = function(raw) if raw == "vpick" then return "pick" end end,
    debug_log = function() end,
  }
end
local m = (function()
LUA_BODY
end)()
local function c(text, preedit, cand_type, start, en)
  return {text=text, preedit=preedit, type=cand_type, start=start or 0, _end=en}
end
local function run(raw, candidates)
  local env = {name_space="phrase_first", engine={
    context={input=raw}, schema={config={get_int=function() return 96 end}}
  }}
  m.init(env)
  local i, iterator_calls = 0, 0
  local input = {iter=function()
    iterator_calls = iterator_calls + 1
    assert(iterator_calls == 1, "filter acquired the candidate iterator twice")
    return function()
      i = i + 1
      return candidates[i]
    end
  end}
  local out = {}
  yield = function(cand) out[#out + 1] = cand.text end
  m.func(input, env)
  return out
end

local out = run("zai", {
  c("Zaire", "zai", "completion", 0, 3),
  c("在", "zai", "sentence", 0, 3),
  c("再", "zai", "sentence", 0, 3),
})
assert(table.concat(out, ",") == "在,再", "prefix English completion leaked into pinyin")

out = run("rang", {
  c("Range", "rang", "table", 0, 4),
  c("让", "rang", "sentence", 0, 4),
  c("让步", "rang bu", "sentence", 0, 7),
})
assert(out[1] == "让", "full-syllable Chinese single character was hidden by exact English")
assert(table.concat(out, ",") == "让,让步,Range", "exact English candidate was lost when Chinese candidate existed")

out = run("github", {
  c("GitHub", "github", "table", 0, 6),
  c("给∫太湖边", "gei tai hu bian", "sentence", 0, 6),
  c("GitHub Copilot", "github", "completion", 0, 6),
})
assert(table.concat(out, ",") == "GitHub", "English exact match mixed unrelated candidate types")

out = run("ji", {
  c("∫", "ji fen", "sentence", 0, 2),
  c("极", "ji", "sentence", 0, 2),
})
assert(table.concat(out, ",") == "极", "integral symbol leaked into ordinary pinyin candidates")

out = run("ceshi", {
  c("测", "ce", "sentence", 0, 2),
  c("测试", "ce shi", "sentence", 0, 5),
  c("册", "ce", "sentence", 0, 2),
})
assert(table.concat(out, ",") == "测试,测,册", "single CJK characters were not demoted stably")

out = run("jian", {
  c("键", "jian", "sentence", 0, 4),
  c("积案", "ji an", "sentence", 0, 4),
})
assert(out[1] == "键", "complete single-syllable reading was split by phrase reordering")

out = run("hello", {
  c("Hello", "hello", "table", 0, 5),
  c("河", "he", "sentence", 0, 2),
  c(string.char(255), "he", "table", 0, 2),
})
assert(table.concat(out, ",") == "Hello,河", "exact English erased usable Chinese fallback")

-- 颜文字/符号串不得被「词组优先」提前（用户第三十轮：大幅减小符号权重）
local KAOMOJI = [["无敌幻影脚！ヽ(ヽ `д′)ヽ`д′)ヽ`д′)┌┛┌┛┌┛★)`з゜)y"]]
out = run("wudi", {
  c(KAOMOJI, "wu di", "sentence", 0, 4),
  c("无敌", "wu di", "sentence", 0, 4),
  c("武", "wu", "sentence", 0, 2),
})
assert(out[1] == "无敌", "kaomoji sentence outranked the normal Chinese word")
assert(out[#out] == KAOMOJI, "kaomoji was not demoted to the end of the window")

out = run("ai", {
  c("╮(╯_╰)╭", "ai", "sentence", 0, 2),
  c("爱", "ai", "sentence", 0, 2),
})
assert(out[1] == "爱", "standalone kaomoji outranked the Chinese character")
assert(out[#out] == "╮(╯_╰)╭", "standalone kaomoji was not demoted")
'''.replace("LUA_BODY", LUA.read_text(encoding="utf-8-sig"))
    try:
        code = source.encode("utf-8")
        result = lib.luaL_loadstring(state, code)
        if result == 0:
            result = lib.lua_pcallk(state, 0, 0, 0, 0, None)
        assert result == 0, lib.lua_tolstring(state, -1, None).decode("utf-8", "replace")
    finally:
        lib.lua_close(state)
        print("PASS phrase_first: English completion suppression, exact-English isolation, stable single-char demotion, full-syllable protection")


if __name__ == "__main__":
    main()
