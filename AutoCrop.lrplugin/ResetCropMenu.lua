local LrApplication = import "LrApplication"
local LrDialogs = import "LrDialogs"
local LrTasks = import "LrTasks"
local CropMath = require "CropMath"

LrTasks.startAsyncTask(function()
  local catalog = LrApplication.activeCatalog()
  local photos = catalog:getTargetPhotos()
  if #photos == 0 then
    LrDialogs.message("AutoCrop", "Select one or more photos first.", "info")
    return
  end
  local answer = LrDialogs.confirm("Reset crop?",
    string.format("This removes the crop and tilt of %d selected photo(s), also crops you made by hand.", #photos),
    "Reset", "Cancel")
  if answer ~= "ok" then return end
  local result = catalog:withWriteAccessDo("AutoCrop: reset crop", function()
    for _, p in ipairs(photos) do p:applyDevelopSettings(CropMath.fullFrame) end
  end, { timeout = 30 })
  if result == "aborted" then
    LrDialogs.message("AutoCrop", "Lightroom was busy and the crops were not reset. Try again in a moment.", "warning")
  end
end)
