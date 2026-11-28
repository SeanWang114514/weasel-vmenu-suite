-- v2：读取 Windows 当前剪贴板，逐行作为候选。
local function read_clipboard()
  local pipe = io.popen('powershell.exe -NoLogo -NoProfile -NonInteractive -Command "Get-Clipboard -Raw" 2> $null')
  if not pipe then return nil end
  local text = pipe:read("*a")
  pipe:close()
  if not text or text == "" then return nil end
  text = text:gsub("\r\n", "\n"):gsub("\r", "\n"):gsub("\n+$", "")
  return text ~= "" and text or nil
end

local function clipboard(input)
  if input ~= "v2" then return end
  local text = read_clipboard()
  if not text then
    yield(Candidate("clipboard", 0, #input, "（剪贴板为空）", "剪贴板"))
    return
  end
  for line in (text .. "\n"):gmatch("(.-)\n") do
    if line ~= "" then yield(Candidate("clipboard", 0, #input, line, "剪贴板")) end
  end
end
return clipboard
