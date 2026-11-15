-- Converts an engine detection into Lightroom crop develop settings.
--
-- The engine reports the frame as a rotated rectangle in the picture as displayed:
-- centre (cx, cy) and size (w, h), normalised to the image, tilt `angle` in degrees
-- (positive = clockwise).
--
-- What Lightroom stores (found by experiment, confirmed against Lightroom's own
-- cropped dimensions):
--   * CropLeft/Top and CropRight/Bottom are two opposite corners of the *tilted*
--     crop rectangle, not the bounds of an axis-aligned one;
--   * they are given in the photo's unrotated sensor frame, so photos that were
--     rotated (orientation BC / DA / CD) must be mapped back;
--   * CropAngle > 0 tilts the crop clockwise.
local M = {}

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- Corners of the rotated rect in pixel units (so rotation is not skewed by
-- the image aspect ratio). Returns four {x, y} pairs.
local function corners(cx, cy, w, h, deg, iw, ih)
  local s, c = math.sin(math.rad(deg)), math.cos(math.rad(deg))
  local px, py, hw, hh = cx * iw, cy * ih, w * iw / 2, h * ih / 2
  local pts = {}
  for _, sg in ipairs({ { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, 1 } }) do
    local ux, uy = sg[1] * hw, sg[2] * hh
    pts[#pts + 1] = { px + c * ux - s * uy, py + s * ux + c * uy }
  end
  return pts
end

local function fits(cx, cy, w, h, deg, iw, ih)
  for _, p in ipairs(corners(cx, cy, w, h, deg, iw, ih)) do
    if p[1] < -0.5 or p[1] > iw + 0.5 or p[2] < -0.5 or p[2] > ih + 0.5 then return false end
  end
  return true
end

-- Shrinks the rect about its centre until the rotated rectangle sits inside the
-- image (Lightroom cannot crop outside the image).
function M.fitInsideImage(d)
  local w, h = d.w, d.h
  local tries = 0
  while not fits(d.cx, d.cy, w, h, d.angle, d.img_w, d.img_h) and tries < 80 do
    w, h = w * 0.99, h * 0.99
    tries = tries + 1
  end
  return w, h
end

-- orientation: "AB" (none), "BC" (displayed = sensor turned 90 clockwise),
-- "CD" (180) or "DA" (90 counter-clockwise), as reported by Lightroom.
function M.toDevelopSettings(d, orientation)
  local w, h = M.fitInsideImage(d)
  local iw, ih = d.img_w, d.img_h          -- displayed size (only the ratio matters)
  local a, b = w * iw, h * ih              -- crop size in displayed pixels

  -- centre, frame size and crop size in the sensor frame
  local sw, sh, sa, sb, scx, scy = iw, ih, a, b, d.cx, d.cy
  if orientation == "BC" then
    sw, sh, sa, sb, scx, scy = ih, iw, b, a, d.cy, 1 - d.cx
  elseif orientation == "DA" then
    sw, sh, sa, sb, scx, scy = ih, iw, b, a, 1 - d.cy, d.cx
  elseif orientation == "CD" then
    scx, scy = 1 - d.cx, 1 - d.cy
  end

  local s, c = math.sin(math.rad(d.angle)), math.cos(math.rad(d.angle))
  local px, py = scx * sw, scy * sh
  local function corner(ux, uy) return px + c * ux - s * uy, py + s * ux + c * uy end
  local x1, y1 = corner(-sa / 2, -sb / 2)
  local x2, y2 = corner(sa / 2, sb / 2)

  return {
    CropLeft = clamp(x1 / sw, 0, 1),
    CropTop = clamp(y1 / sh, 0, 1),
    CropRight = clamp(x2 / sw, 0, 1),
    CropBottom = clamp(y2 / sh, 0, 1),
    CropAngle = d.angle,
  }
end

M.fullFrame = { CropLeft = 0, CropRight = 1, CropTop = 0, CropBottom = 1, CropAngle = 0 }

function M.isFullFrame(crop)
  return math.abs(crop.CropLeft) < 1e-4 and math.abs(crop.CropTop) < 1e-4
    and math.abs(crop.CropRight - 1) < 1e-4 and math.abs(crop.CropBottom - 1) < 1e-4
    and math.abs(crop.CropAngle) < 1e-4
end

return M
