local LrPrefs = import "LrPrefs"

local M = {}

M.aspects = {
  { title = "Automatic (35 mm film)", value = "auto" },
  { title = "No aspect lock", value = "none" },
  { title = "3:2 (35 mm, 6×9)", value = 1.5 },
  { title = "4:3 (6×4.5)", value = 4 / 3 },
  { title = "5:4 (4×5)", value = 1.25 },
  { title = "7:6 (6×7)", value = 7 / 6 },
  { title = "1:1 (6×6)", value = 1.0 },
  { title = "16:9", value = 16 / 9 },
  { title = "65:24 (XPan)", value = 65 / 24 },
}

-- "print": flatbed or film-scanner scans, a picture with nothing but white around it.
-- "film": film photographed with a camera, a picture inside a film rim.
M.scanTypes = {
  { title = "Prints and scanner scans (white around the picture)", value = "print" },
  { title = "Film photographed with a camera (film rim visible)", value = "film" },
}

M.defaults = {
  scanType = "print",
  -- prints
  removePaperBorder = true,
  printTrimPercent = 0.2,
  -- film
  aspect = "auto",
  trimPercent = 0.6,
  -- both
  flagLowConfidence = true,
}

function M.load()
  local prefs = LrPrefs.prefsForPlugin()
  local s = {}
  for k, v in pairs(M.defaults) do
    if prefs[k] == nil then s[k] = v else s[k] = prefs[k] end
  end
  return s
end

function M.save(s)
  local prefs = LrPrefs.prefsForPlugin()
  for k in pairs(M.defaults) do prefs[k] = s[k] end
end

return M
