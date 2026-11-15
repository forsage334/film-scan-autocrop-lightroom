local LrApplication = import "LrApplication"
local LrDialogs = import "LrDialogs"
local LrLogger = import "LrLogger"
local LrTasks = import "LrTasks"

local LastRun = require "LastRun"

local logger = LrLogger("AutoCrop")
logger:enable("logfile")

LrTasks.startAsyncTask(function()
  local catalog = LrApplication.activeCatalog()
  local last = LastRun.load()
  if not last then
    LrDialogs.message("AutoCrop", "There is no earlier AutoCrop run to take back.", "info")
    return
  end
  local when = os.date("%Y-%m-%d %H:%M", last.date or os.time())
  local answer = LrDialogs.confirm("Restore earlier crops?",
    string.format("Put back the crops that %d photo(s) had before the AutoCrop run of %s.", #last.items, when),
    "Restore", "Cancel")
  if answer ~= "ok" then return end

  local photos = {}
  local missing = 0
  for _, item in ipairs(last.items) do
    local photo = catalog:findPhotoByUuid(item.uuid)
    if photo then photos[#photos + 1] = { photo = photo, crop = item.crop } else missing = missing + 1 end
  end
  local result = catalog:withWriteAccessDo("AutoCrop: restore earlier crops", function()
    for _, e in ipairs(photos) do e.photo:applyDevelopSettings(e.crop) end
  end, { timeout = 30 })
  if result == "aborted" then
    LrDialogs.message("AutoCrop", "Lightroom was busy and nothing was restored. Try again in a moment.", "warning")
    return
  end
  LastRun.clear()
  logger:info(string.format("restored %d crop(s), %d photo(s) not found", #photos, missing))
  local msg = string.format("Restored the crops of %d photo(s).", #photos)
  if missing > 0 then msg = msg .. string.format("\n%d photo(s) are no longer in this catalog.", missing) end
  LrDialogs.message("AutoCrop", msg, "info")
end)
