-- Reads how the photo is rotated relative to the sensor frame, which is the frame
-- Lightroom stores crops in.
--
-- LrTasks.pcall is required: catalog calls yield, and a plain pcall around them
-- fails silently.
local LrTasks = import "LrTasks"

local M = {}

function M.try(photo, key)
  local ok, v = LrTasks.pcall(function() return photo:getRawMetadata(key) end)
  if ok then return v, nil end
  return nil, tostring(v)
end

function M.dimsText(d)
  if type(d) == "table" and d.width and d.height then return d.width .. "x" .. d.height end
  return "nil"
end

-- Returns "AB", "BC", "CD", "DA" (or "unsupported" for mirrored photos) and a description for the log.
function M.resolve(photo)
  local native, err = M.try(photo, "orientation")
  local info = "native=" .. tostring(native) .. (err and (" (error: " .. err .. ")") or "")
  if native == "BC" or native == "DA" or native == "CD" then return native, info end
  -- mirrored variants: the crop mapping for these has not been verified
  if native == "BA" or native == "DC" or native == "CB" or native == "AD" then return "unsupported", info end
  return "AB", info
end

return M
