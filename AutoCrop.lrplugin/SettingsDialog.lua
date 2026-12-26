local LrBinding = import "LrBinding"
local LrDialogs = import "LrDialogs"
local LrFunctionContext = import "LrFunctionContext"
local LrView = import "LrView"

local Settings = require "Settings"
local Version = require "Version"

local M = {}

local function round1(v) return math.floor((tonumber(v) or 0) * 10 + 0.5) / 10 end

local function percentOf(key)
  return LrView.bind {
    key = key,
    transform = function(v) return string.format("%.1f %%", round1(v)) end,
  }
end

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

    local scanTypeItems = {}
    for _, t in ipairs(Settings.scanTypes) do
      scanTypeItems[#scanTypeItems + 1] = { title = t.title, value = t.value }
    end
    -- only the settings of the chosen scan type can be changed
    local function enabledFor(scanType)
      return LrView.bind { key = "scanType", transform = function(v) return v == scanType end }
    end

    local contents = f:column {
      bind_to_object = props,
      spacing = f:control_spacing(),
      f:row {
        f:static_text { title = "Scan type:", width = 100, alignment = "right" },
        f:popup_menu { items = scanTypeItems, value = LrView.bind "scanType", width = 380 },
      },
      f:separator { fill_horizontal = 1 },
      f:static_text { title = "Prints and scanner scans", font = "<system/bold>" },
      f:row {
        f:spacer { width = 100 },
        f:checkbox {
          title = "Also cut off the print's own white paper border",
          value = LrView.bind "removePaperBorder",
          enabled = enabledFor("print"),
        },
      },
      f:row {
        f:static_text { title = "Trim inward:", width = 100, alignment = "right" },
        f:slider {
          value = LrView.bind "printTrimPercent", min = -1, max = 3, width = 200,
          enabled = enabledFor("print"),
        },
        f:static_text { width = 60, title = percentOf("printTrimPercent") },
      },
      f:separator { fill_horizontal = 1 },
      f:static_text { title = "Film photographed with a camera", font = "<system/bold>" },
      f:row {
        f:static_text { title = "Aspect ratio:", width = 100, alignment = "right" },
        f:popup_menu {
          items = aspectItems, value = LrView.bind "aspect", width = 220,
          enabled = enabledFor("film"),
        },
      },
      f:row {
        f:spacer { width = 100 },
        f:static_text { title = "Automatic uses the sprocket holes of 35 mm film where visible, otherwise 3:2." },
      },
      f:row {
        f:static_text { title = "Trim inward:", width = 100, alignment = "right" },
        f:slider {
          value = LrView.bind "trimPercent", min = -1, max = 3, width = 200,
          enabled = enabledFor("film"),
        },
        f:static_text { width = 60, title = percentOf("trimPercent") },
      },
      f:separator { fill_horizontal = 1 },
      f:row {
        f:spacer { width = 100 },
        f:static_text { title = "Trim is per side, as a share of the picture. Higher crops tighter; negative keeps some edge." },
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
      s.trimPercent = round1(s.trimPercent)
      s.printTrimPercent = round1(s.printTrimPercent)
      Settings.save(s)
      return true
    end
    return false
  end)
end

return M
