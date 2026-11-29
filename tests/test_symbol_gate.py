import ctypes
import sys
from pathlib import Path


DLL = Path(sys.argv[1])
LUA = (Path(sys.argv[2]) if len(sys.argv) > 2 else
       Path(__file__).resolve().parents[1] / "rime-sandbox" / "lua" / "symbol_gate.lua")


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
    source = r"""
package.preload.vmenu_core = function()
  return {
    mode_of = function(raw) if raw == "vpick" then return "pick" end end,
    debug_log = function() end,
  }
end
local m = (function()
LUA_BODY
end)()
local function c(text, cand_type)
  return {text=text, type=cand_type or "sentence", start=0, _end=2}
end
local function run(raw, candidates)
  local env = {name_space="symbol_gate", engine={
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

-- emoji（simplifier@emoji 产出）必须压到正常中文候选之后
local EMOJI = "\240\159\152\178"   -- 哭笑脸
local out = run("ai", {c(EMOJI), c("啊"), c("爱")})
assert(table.concat(out, ",") == "啊,爱," .. EMOJI, "emoji outranked normal Chinese candidates")

-- 颜文字带汉字前缀也要降权（用户截图里的那条）
local KAOMOJI = [["无敌幻影脚！ヽ(ヽ `д′)ヽ`д′)ヽ`д′)┌┛┌┛┌┛★)`з゜)y"]]
out = run("wudi", {c(KAOMOJI), c("无敌"), c("武")})
assert(out[1] == "无敌", "kaomoji outranked normal Chinese word")
assert(out[#out] == KAOMOJI, "kaomoji was not demoted")

-- 直接输入颜文字编码时（候选全是符号）顺序不变，仍可选中
local K2 = "╮(╯_╰)╭"
out = run("kmj", {c(K2), c("\240\159\152\173")})
assert(table.concat(out, ",") == K2 .. ",\240\159\152\173", "all-symbol window must keep original order")

-- v 菜单 / v 子模式直接放行（符号面板必须保持原优先级）
out = run("v1", {c(K2, "vmenu"), c("一")})
assert(out[1] == K2, "v menu candidates must pass through unchanged")
out = run("vpick", {c(K2, "vmenu")})
assert(out[1] == K2, "v sub-mode must pass through unchanged")

-- 英文与常用语不受影响：ASCII 一律算正常
out = run("github", {c("GitHub"), c("GitHub Copilot"), c("给")})
assert(table.concat(out, ",") == "GitHub,GitHub Copilot,给", "ASCII candidates were demoted")

-- 正常中文标点不被当成符号
out = run("ceshi", {c("测试，"), c("测试")})
assert(table.concat(out, ",") == "测试，,测试", "Chinese punctuation was treated as a symbol")

-- 置顶候选（pinned）永远保留原位
out = run("ai", {c("\240\159\152\178", "pinned"), c("爱")})
assert(out[1] == EMOJI, "pinned candidate was demoted")
"""
    source = source.replace("LUA_BODY", LUA.read_text(encoding="utf-8"))
    lib.luaL_loadstring(state, source.encode("utf-8"))
    if lib.lua_pcallk(state, 0, 0, 0, 0, None) != 0:
        print(lib.lua_tolstring(state, -1, None).decode("utf-8", "replace"))
        lib.lua_close(state)
        raise SystemExit(1)
    lib.lua_close(state)
    print("symbol_gate: PASS")


main()
