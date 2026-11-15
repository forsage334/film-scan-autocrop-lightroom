-- Human readable plug-in version, from Info.lua.
local ok, info = pcall(require, "Info")
if ok and type(info) == "table" and info.VERSION then
  local v = info.VERSION
  return string.format("%d.%d.%d.%d", v.major, v.minor, v.revision, v.build)
end
return "?"
