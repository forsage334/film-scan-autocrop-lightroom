local LrTasks = import "LrTasks"
LrTasks.startAsyncTask(function()
  require("SettingsDialog").show()
end)
