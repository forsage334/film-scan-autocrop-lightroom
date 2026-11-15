local LrBinding = import "LrBinding"
local LrDialogs = import "LrDialogs"
local LrFunctionContext = import "LrFunctionContext"
local LrView = import "LrView"

local Settings = require "Settings"
local Version = require "Version"

local M = {}

function M.show()
  return LrFunctionContext.callWithContext("AutoCropSettings", function(context)
    local f = LrView.osFactory()
    local props = LrBinding.makePropertyTable(context)
    local current = Settings.load()
    for k, v in pairs(current) do props[k] = v end

    local aspectItems = {}
    for _, a in ipairs(Settings.aspects) do
      aspectItems[#aspectItems + 1] = { title = a.title, value = a.value }
    end

    local contents = f:column {
      bind_to_object = props,
      spacing = f:control_spacing(),
      f:row {
        f:static_text { title = "Aspect ratio:", width = 100, alignment = "right" },
        f:popup_menu { items = aspectItems, value = LrView.bind "aspect", width = 220 },
      },
      f:row {
        f:spacer { width = 100 },
        f:static_text { title = "Automatic uses the sprocket holes of 35 mm film where visible, otherwise 3:2." },
      },
      f:row {
        f:static_text { title = "Trim inward:", width = 100, alignment = "right" },
        f:slider { value = LrView.bind "trimPercent", min = -1, max = 3, width = 200 },
        f:static_text {
          width = 60,
          title = LrView.bind {
            key = "trimPercent",
            transform = function(v) return string.format("%.1f %%", math.floor((v or 0) * 10 + 0.5) / 10) end,
          },
        },
      },
      f:row {
        f:spacer { width = 100 },
        f:static_text { title = "Per side, as a share of the frame. Higher crops tighter; negative keeps some film rim." },
      },
      f:row {
        f:spacer { width = 100 },
        f:checkbox { title = "Tag uncertain crops with the keyword “AutoCrop: check”", value = LrView.bind "flagLowConfidence" },
      },
    }

    local result = LrDialogs.presentModalDialog {
      title = "AutoCrop " .. Version .. " – settings",
      contents = contents,
      actionVerb = "Save",
    }
    if result == "ok" then
      local s = {}
      for k in pairs(Settings.defaults) do s[k] = props[k] end
      s.trimPercent = math.floor((s.trimPercent or 0) * 10 + 0.5) / 10
      Settings.save(s)
      return true
    end
    return false
  end)
end

return M
