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
  local bin = LrPathUtils.child(_PLUGIN.path, "bin")
  if WIN_ENV then
    return LrPathUtils.child(LrPathUtils.child(bin, "win"), "autocrop.exe")
  end
  return LrPathUtils.child(LrPathUtils.child(bin, "mac"), "autocrop")
end

local function run(cmd)
  if WIN_ENV then
    -- LrTasks.execute runs `cmd /c <command>`; cmd strips the first and last quote of a
    -- command that starts with a quote, so wrap the whole command once more.
    cmd = '"' .. cmd .. '"'
  end
  return LrTasks.execute(cmd)
end

local function readAll(path)
  local f = io.open(path, "r")
  if not f then return nil end
  local text = f:read("*a")
  f:close()
  return text
end

-- nil if the engine is in place, otherwise a message for the user.
function M.missing()
  local exe = binaryPath()
  if LrFileUtils.exists(exe) then return nil end
  return "The detection engine is missing: " .. exe .. "\n\nInstall the plug-in from the finished zip file (the source code alone does not contain it), or check whether an antivirus program removed it."
end

-- images: array of { id = "...", path = "..." }; options: { mode, aspect, margin, ... }
-- threads: how many images to analyse at once (nil: one per core, at most 8).
-- reportPath: text file for what was measured on each print (nil: none).
-- Returns a table keyed by id, or nil, errorMessage.
function M.detect(images, options, workDir, tag, threads, reportPath)
  tag = tag or "1"
  local missing = M.missing()
  if missing then return nil, missing end
  local exe = binaryPath()
  if MAC_ENV then
    -- best effort: downloaded plugins are quarantined and may lose the exec bit
    run("chmod +x " .. quote(exe) .. " 2>/dev/null; xattr -dr com.apple.quarantine " .. quote(exe) .. " 2>/dev/null")
  end

  local manifestPath = LrPathUtils.child(workDir, "manifest-" .. tag .. ".json")
  local outPath = LrPathUtils.child(workDir, "result-" .. tag .. ".json")
  local errPath = LrPathUtils.child(workDir, "engine-" .. tag .. ".txt")
  if LrFileUtils.exists(outPath) then LrFileUtils.delete(outPath) end

  local f = io.open(manifestPath, "w")
  if not f then return nil, "Cannot write " .. manifestPath end
  f:write(json.encode({ options = options, images = images }))
  f:close()

  local code = run(quote(exe) .. " detect --manifest " .. quote(manifestPath) .. " --out " .. quote(outPath)
    .. (threads and (" --threads " .. tostring(threads)) or "")
    .. (reportPath and (" --report " .. quote(reportPath)) or "") .. " 2> " .. quote(errPath))
  if code ~= 0 or not LrFileUtils.exists(outPath) then
    local said = (readAll(errPath) or ""):gsub("%s+$", "")
    return nil, "Detection engine failed (exit code " .. tostring(code) .. ")" .. (said ~= "" and ("\n" .. said) or "")
  end

  local text = readAll(outPath) or ""
  local ok, parsed = pcall(json.decode, text)
  if not ok or type(parsed) ~= "table" or not parsed.results then
    return nil, "Could not read the engine's result file"
  end
  local byId = {}
  for _, r in ipairs(parsed.results) do byId[r.id] = r end
  return byId
end

return M
