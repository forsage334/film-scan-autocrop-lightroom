return {
  LrSdkVersion = 6.0,
  LrSdkMinimumVersion = 6.0,
  LrToolkitIdentifier = "com.agiagoulas.filmscanautocrop",
  LrPluginName = "AutoCrop",
  LrPluginInfoUrl = "https://github.com/agiagoulas/film-scan-autocrop-lightroom",
  LrPluginInfoProvider = "PluginInfoProvider.lua",

  LrLibraryMenuItems = {
    { title = "Auto-crop selected photos", file = "AutoCropMenu.lua" },
    { title = "Auto-crop settings…", file = "SettingsMenu.lua" },
    { title = "Restore crops from before the last run", file = "RestoreMenu.lua" },
    { title = "Reset crop on selected photos", file = "ResetCropMenu.lua" },
  },

  -- also reachable from the Develop module (File > Plug-in Extras)
  LrExportMenuItems = {
    { title = "AutoCrop: crop selected photos", file = "AutoCropMenu.lua" },
    { title = "AutoCrop: restore crops from before the last run", file = "RestoreMenu.lua" },
  },

  VERSION = { major = 0, minor = 2, revision = 0, build = 14 },
}
