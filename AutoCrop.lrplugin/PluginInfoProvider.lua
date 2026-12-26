local LrColor = import "LrColor"
local LrHttp = import "LrHttp"
local LrTasks = import "LrTasks"

local Version = require "Version"

local URL = "https://github.com/agiagoulas/film-scan-autocrop-lightroom"

return {
  sectionsForTopOfDialog = function(f, _)
    return {
      {
        title = "AutoCrop for print and film scans " .. Version,
        f:row {
          f:static_text { title = "Author:", width = 70, alignment = "right" },
          f:static_text { title = "Alexander Giagoulas" },
        },
        f:row {
          f:static_text { title = "Source:", width = 70, alignment = "right" },
          f:static_text {
            title = URL,
            text_color = LrColor(0.1, 0.35, 0.9),
            mouse_down = function() LrHttp.openUrlInBrowser(URL) end,
          },
        },
        f:row {
          f:spacer { width = 70 },
          f:push_button {
            title = "Settings…",
            action = function()
              LrTasks.startAsyncTask(function() require("SettingsDialog").show() end)
            end,
          },
        },
      },
    }
  end,
}
