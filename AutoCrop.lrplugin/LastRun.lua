-- Remembers the crops photos had before the last AutoCrop run, so that the run can be
-- taken back ("Restore crops from before the last run"), also after Lightroom restarts.
local LrPrefs = import "LrPrefs"

local M = {}

-- items: array of { uuid = "...", crop = { CropLeft = .., ... } }
function M.save(items)
  local prefs = LrPrefs.prefsForPlugin()
  prefs.lastRun = { date = os.time(), items = items }
end

function M.load()
  local prefs = LrPrefs.prefsForPlugin()
  local r = prefs.lastRun
  if type(r) == "table" and type(r.items) == "table" and #r.items > 0 then return r end
  return nil
end

function M.clear()
  LrPrefs.prefsForPlugin().lastRun = nil
end

return M
