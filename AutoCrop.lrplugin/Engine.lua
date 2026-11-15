local LrFileUtils = import "LrFileUtils"
local LrPathUtils = import "LrPathUtils"
local LrTasks = import "LrTasks"

local json = require "json"

local M = {}

-- macOS: single quotes for the shell. Windows: double quotes for cmd.exe (a path cannot
-- contain a double quote there).
local function quote(p)
  if WIN_ENV then
    return '"' .. p .. '"'
  end
  return "'" .. p:gsub("'", "'\\''") .. "'"
end

local function binaryPath()
  if WIN_ENV then
    return LrPathUtils.child(LrPathUtils.child(_PLUGIN.path, "bin/win"), "autocrop.exe")
  end
  return LrPathUtils.child(LrPathUtils.child(_PLUGIN.path, "bin/mac"), "autocrop")
end

local function run(cmd)
  if WIN_ENV then
    -- LrTasks.execute runs `cmd /c <command>`; cmd strips the first and last quote of a
    -- command that starts with a quote, so wrap the whole command once more.
    cmd = '"' .. cmd .. '"'
  end
  return LrTasks.execute(cmd)
end

-- images: array of { id = "...", path = "..." }; options: { aspect, margin, ... }
-- Returns a table keyed by id, or nil, errorMessage.
function M.detect(images, options, workDir, tag)
  tag = tag or "1"
  local exe = binaryPath()
  if not LrFileUtils.exists(exe) then
    return nil, "Detection engine not found at " .. exe .. ". Run scripts/build.sh first (macOS) or reinstall the plug-in."
  end
  if MAC_ENV then
    -- best effort: downloaded plugins are quarantined and may lose the exec bit
    run("chmod +x " .. quote(exe) .. " 2>/dev/null; xattr -dr com.apple.quarantine " .. quote(exe) .. " 2>/dev/null")
  end

  local manifestPath = LrPathUtils.child(workDir, "manifest-" .. tag .. ".json")
  local outPath = LrPathUtils.child(workDir, "result-" .. tag .. ".json")
  LrFileUtils.delete(outPath)

  local f = io.open(manifestPath, "w")
  if not f then return nil, "Cannot write " .. manifestPath end
  f:write(json.encode({ options = options, images = images }))
  f:close()

  local code = run(quote(exe) .. " detect --manifest " .. quote(manifestPath) .. " --out " .. quote(outPath))
  if code ~= 0 or not LrFileUtils.exists(outPath) then
    return nil, "Detection engine failed (exit code " .. tostring(code) .. ")"
  end

  local rf = io.open(outPath, "r")
  local text = rf:read("*a")
  rf:close()
  local ok, parsed = pcall(json.decode, text)
  if not ok or type(parsed) ~= "table" or not parsed.results then
    return nil, "Could not read the engine's result file"
  end
  local byId = {}
  for _, r in ipairs(parsed.results) do byId[r.id] = r end
  return byId
end

return M
