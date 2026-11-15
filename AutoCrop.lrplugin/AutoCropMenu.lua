local LrApplication = import "LrApplication"
local LrDialogs = import "LrDialogs"
local LrExportSession = import "LrExportSession"
local LrFileUtils = import "LrFileUtils"
local LrLogger = import "LrLogger"
local LrDate = import "LrDate"
local LrFunctionContext = import "LrFunctionContext"
local LrPathUtils = import "LrPathUtils"
local LrProgressScope = import "LrProgressScope"
local LrTasks = import "LrTasks"

local CropMath = require "CropMath"
local Engine = require "Engine"
local Settings = require "Settings"

-- The engine analyses at 1000 px; previews at exactly twice that scale down cleanly, which
-- keeps the results steady (other sizes changed the outcome on some scans).
local PREVIEW_SIZE = 2000
-- Below this confidence there is no usable frame: the photo keeps its previous crop.
local MIN_CONFIDENCE = 0.35
local FLAG_KEYWORD = "AutoCrop: check"
local logger = LrLogger("AutoCrop")
logger:enable("logfile")

local Orientation = require "Orientation"
local Version = require "Version"
local LastRun = require "LastRun"

local CROP_KEYS = { "CropLeft", "CropRight", "CropTop", "CropBottom", "CropAngle" }

local function currentCrop(photo)
  local ds = photo:getDevelopSettings()
  local full = CropMath.fullFrame
  local crop = {}
  for _, k in ipairs(CROP_KEYS) do
    if ds[k] ~= nil then crop[k] = ds[k] else crop[k] = full[k] end
  end
  return crop
end

local CHUNK = 12

-- Catalog writes wait up to 30 s for Lightroom instead of failing at once when it is busy.
local function write(catalog, name, fn)
  local result = catalog:withWriteAccessDo(name, fn, { timeout = 30 })
  if result == "aborted" then
    error("Lightroom was busy and the catalog could not be changed. Wait until it has finished and try again.")
  end
end

-- Folders left behind by an earlier run that was interrupted.
local function cleanStaleTemp()
  local temp = LrPathUtils.getStandardFilePath("temp")
  for path in LrFileUtils.directoryEntries(temp) do
    local name = LrPathUtils.leafName(path)
    if name:match("^autocrop%-%d+$") then
      local attr = LrFileUtils.fileAttributes(path)
      local t = attr and attr.fileModificationDate
      if t and LrDate.currentTime() - t > 86400 then LrFileUtils.delete(path) end
    end
  end
end

-- state: filled in as the run goes, so that the caller can put crops back if the run fails.
local function run(context, state)
  local catalog = LrApplication.activeCatalog()
  local photos = catalog:getTargetPhotos()
  if #photos == 0 then
    LrDialogs.message("AutoCrop", "Select one or more photos first.", "info")
    return
  end

  -- Videos cannot be cropped; exporting them would also copy the whole file.
  local videos = 0
  do
    local meta = catalog:batchGetRawMetadata(photos, { "isVideo" })
    local stills = {}
    for _, p in ipairs(photos) do
      if meta[p] and meta[p].isVideo then videos = videos + 1 else stills[#stills + 1] = p end
    end
    photos = stills
  end
  if #photos == 0 then
    LrDialogs.message("AutoCrop", "Only videos are selected. AutoCrop works on photos.", "info")
    return
  end

  -- With nothing selected Lightroom hands over every photo in the grid or filmstrip.
  if catalog:getTargetPhoto() == nil then
    local answer = LrDialogs.confirm("No photos are selected",
      string.format("AutoCrop would run on all %d photos shown in the grid or filmstrip. Crop them all?", #photos),
      string.format("Crop all %d photos", #photos), "Cancel")
    if answer ~= "ok" then return end
  end

  local settings = Settings.load()
  local progress = LrProgressScope { title = "AutoCrop", functionContext = context }
  progress:setCancelable(true)
  progress:setCaption("Preparing…")

  LrTasks.pcall(cleanStaleTemp)
  local workDir = LrPathUtils.child(LrPathUtils.getStandardFilePath("temp"), "autocrop-" .. tostring(os.time()))
  LrFileUtils.createAllDirectories(workDir)
  local function cleanup() LrFileUtils.delete(workDir) end
  state.cleanup = cleanup

  logger:info("AutoCrop " .. Version .. " started on " .. #photos .. " photo(s)")

  -- 1. Remember the current crops and show the full frame so the previews are uncropped.
  -- Only photos that actually have a crop are touched: every write makes Lightroom
  -- update the photo's metadata (XMP) again.
  local original, changed = {}, {}
  for _, p in ipairs(photos) do
    original[p.localIdentifier] = currentCrop(p)
    if not CropMath.isFullFrame(original[p.localIdentifier]) then changed[#changed + 1] = p end
  end
  if #changed > 0 then
    -- from here on a failed run must put the crops back (see the caller)
    state.restore = function()
      write(catalog, "AutoCrop: restore crops", function()
        for _, p in ipairs(changed) do p:applyDevelopSettings(original[p.localIdentifier]) end
      end)
    end
    write(catalog, "AutoCrop: prepare", function()
      for _, p in ipairs(changed) do p:applyDevelopSettings(CropMath.fullFrame) end
    end)
  end

  local function restore()
    if state.restore then state.restore() end
    state.restore = nil
  end

  -- 2. Render small previews.
  local previewDir = LrPathUtils.child(workDir, "previews")
  LrFileUtils.createAllDirectories(previewDir)
  local session = LrExportSession {
    photosToExport = photos,
    exportSettings = {
      LR_format = "JPEG",
      LR_jpeg_quality = 0.8,
      LR_export_colorSpace = "sRGB",
      LR_export_destinationType = "specificFolder",
      LR_export_destinationPathPrefix = previewDir,
      LR_export_useSubfolder = false,
      LR_collisionHandling = "rename",
      LR_reimportExportedPhoto = false,
      LR_size_doConstrain = true,
      LR_size_doNotEnlarge = true,
      LR_size_maxWidth = PREVIEW_SIZE,
      LR_size_maxHeight = PREVIEW_SIZE,
      LR_size_resizeType = "longEdge",
      LR_size_units = "pixels",
      LR_outputSharpeningOn = false,
      LR_minimizeEmbeddedMetadata = true,
      LR_metadata_keywordOptions = "flat",
    },
  }

  local images, photoById, failed = {}, {}, {}
  local total, done = #photos, 0
  for _, rendition in session:renditions() do
    if progress:isCanceled() then break end
    local ok, pathOrMessage = rendition:waitForRender()
    local photo = rendition.photo
    if ok then
      local id = tostring(photo.localIdentifier)
      images[#images + 1] = { id = id, path = pathOrMessage }
      photoById[id] = photo
    else
      failed[#failed + 1] = photo
    end
    done = done + 1
    progress:setPortionComplete(done, total * 2)
    progress:setCaption(string.format("Rendering previews (%d/%d)", done, total))
  end

  if progress:isCanceled() then
    restore()
    cleanup()
    progress:done()
    return
  end

  -- 3. Detect.
  progress:setCaption("Detecting frames…")
  local options = {
    margin = -(settings.trimPercent or 0) / 100,
  }
  -- "Automatic": 35 mm film. The sprocket holes give the size and place of the frame where
  -- they are visible; otherwise 3:2 is assumed. A fixed ratio other than 3:2 switches the holes off.
  options.use_sprockets = false
  if settings.aspect == "auto" then
    options.aspect = 1.5
    options.use_sprockets = true
  elseif type(settings.aspect) == "number" then
    options.aspect = settings.aspect
    options.use_sprockets = math.abs(settings.aspect - 1.5) < 1e-6
  end
  -- Detect in small batches so that progress shows and the run can be cancelled.
  local results, engineError = {}, nil
  local detected = 0
  for first = 1, #images, CHUNK do
    if progress:isCanceled() then break end
    local chunk = {}
    for i = first, math.min(first + CHUNK - 1, #images) do chunk[#chunk + 1] = images[i] end
    local r, err = Engine.detect(chunk, options, workDir, tostring(first))
    if r then
      for id, v in pairs(r) do results[id] = v end
    else
      engineError = err
    end
    detected = detected + #chunk
    progress:setPortionComplete(total + detected, total * 2)
    progress:setCaption(string.format("Detecting frames (%d/%d)", detected, #images))
  end

  if progress:isCanceled() then
    restore()
    cleanup()
    progress:done()
    return
  end
  if next(results) == nil and #images > 0 then
    restore()
    cleanup()
    progress:done()
    LrDialogs.message("AutoCrop", engineError or "No photo could be analysed.", "critical")
    return
  end

  -- 4. Apply crops in one undoable step.
  -- flagged: cropped but uncertain. noFrame: analysed, but no usable frame (keeps its crop).
  -- unreadable: could not be rendered or analysed. mirrored: not supported.
  local applied, flagged, noFrame, unreadable = 0, {}, {}, {}
  local toRestore, mirrored, appliedPhotos = {}, {}, {}
  for _, p in ipairs(failed) do
    unreadable[#unreadable + 1] = p
    toRestore[#toRestore + 1] = p
  end

  write(catalog, "AutoCrop", function()
    local flagKeyword, alreadyFlagged = nil, {}
    if settings.flagLowConfidence then
      flagKeyword = catalog:createKeyword(FLAG_KEYWORD, {}, false, nil, true)
      for _, p in ipairs(flagKeyword:getPhotos()) do alreadyFlagged[p.localIdentifier] = true end
    end
    local function tag(photo)
      if flagKeyword and not alreadyFlagged[photo.localIdentifier] then photo:addKeyword(flagKeyword) end
    end
    for id, photo in pairs(photoById) do
      local r = results[id]
      if not (r and r.ok) then
        logger:info(photo:getFormattedMetadata("fileName") .. " could not be analysed: " .. tostring(r and r.error or engineError))
        unreadable[#unreadable + 1] = photo
        toRestore[#toRestore + 1] = photo
      elseif r.confidence < MIN_CONFIDENCE then
        logger:info(string.format("%s no usable frame (conf=%.2f): crop left as it was",
          photo:getFormattedMetadata("fileName"), r.confidence))
        noFrame[#noFrame + 1] = photo
        toRestore[#toRestore + 1] = photo
        tag(photo)
      else
        local orientation, orientationInfo = Orientation.resolve(photo)
        if orientation == "unsupported" then
          logger:info(photo:getFormattedMetadata("fileName") .. " is mirrored: skipped [" .. orientationInfo .. "]")
          mirrored[#mirrored + 1] = photo
          toRestore[#toRestore + 1] = photo
        else
          local dev = CropMath.toDevelopSettings(r, orientation)
          logger:info(string.format("%s orientation=%s [%s] engine cx=%.3f cy=%.3f w=%.3f h=%.3f angle=%.2f conf=%.2f -> L=%.3f T=%.3f R=%.3f B=%.3f A=%.2f",
            photo:getFormattedMetadata("fileName"), orientation, orientationInfo, r.cx, r.cy, r.w, r.h, r.angle, r.confidence,
            dev.CropLeft, dev.CropTop, dev.CropRight, dev.CropBottom, dev.CropAngle))
          photo:applyDevelopSettings(dev)
          applied = applied + 1
          appliedPhotos[#appliedPhotos + 1] = photo
          if r.confidence < 0.5 then
            flagged[#flagged + 1] = photo
            tag(photo)
          elseif flagKeyword and alreadyFlagged[photo.localIdentifier] then
            photo:removeKeyword(flagKeyword)
          end
        end
      end
    end
    for _, p in ipairs(toRestore) do
      if not CropMath.isFullFrame(original[p.localIdentifier]) then p:applyDevelopSettings(original[p.localIdentifier]) end
    end
  end)
  state.restore = nil   -- the crops are final from here on

  -- remember what the photos looked like before, so the run can be taken back
  local items = {}
  for _, p in ipairs(appliedPhotos) do
    local uuid = Orientation.try(p, "uuid")
    if uuid then items[#items + 1] = { uuid = uuid, crop = original[p.localIdentifier] } end
  end
  if #items > 0 then LastRun.save(items) end

  cleanup()
  progress:setPortionComplete(1, 1)
  progress:done()

  local function names(list)
    local out = {}
    for i, p in ipairs(list) do
      if i > 25 then
        out[#out + 1] = string.format("… and %d more", #list - 25)
        break
      end
      out[#out + 1] = p:getFormattedMetadata("fileName")
    end
    return table.concat(out, "\n")
  end

  local msg = string.format("Cropped %d of %d photos.", applied, total)
  local parts = {}
  local tagged = settings.flagLowConfidence and (" (tagged “" .. FLAG_KEYWORD .. "”)") or ""
  if #flagged > 0 then
    parts[#parts + 1] = string.format("Not sure about %d photo(s)%s:\n%s", #flagged, tagged, names(flagged))
  end
  if #noFrame > 0 then
    parts[#parts + 1] = string.format("Found no usable frame in %d photo(s); they kept their previous crop%s:\n%s",
      #noFrame, tagged, names(noFrame))
  end
  if #unreadable > 0 then
    parts[#parts + 1] = string.format("Could not read %d photo(s) (offline, missing or damaged file?); they kept their previous crop:\n%s",
      #unreadable, names(unreadable))
  end
  if #mirrored > 0 then
    parts[#parts + 1] = string.format("Skipped %d mirrored photo(s), which are not supported yet:\n%s", #mirrored, names(mirrored))
  end
  if videos > 0 then
    parts[#parts + 1] = string.format("Left out %d video(s).", videos)
  end
  local info = table.concat(parts, "\n\n")

  -- photos worth a look: uncertain crops and photos without a usable frame
  local check = {}
  for _, p in ipairs(flagged) do check[#check + 1] = p end
  for _, p in ipairs(noFrame) do check[#check + 1] = p end
  if #check > 0 then
    local choice = LrDialogs.confirm(msg, info, "Select uncertain photos", "OK")
    if choice == "ok" then
      catalog:setSelectedPhotos(check[1], check)
    end
  else
    LrDialogs.message(msg, info ~= "" and info or nil, "info")
  end
end

LrTasks.startAsyncTask(function()
  LrFunctionContext.callWithContext("AutoCrop", function(context)
    local state = {}
    local ok, err = LrTasks.pcall(run, context, state)
    if not ok then
      logger:error("run failed: " .. tostring(err))
      -- put back the crops that were reset for the previews, and remove the temp folder
      local note = ""
      if state.restore then
        if LrTasks.pcall(state.restore) then
          note = "\n\nThe crops your photos had before the run were put back."
        else
          note = "\n\nThe crops your photos had before the run could not be put back automatically. Use Edit ▸ Undo."
        end
      end
      if state.cleanup then LrTasks.pcall(state.cleanup) end
      LrDialogs.message("AutoCrop", "Unexpected error: " .. tostring(err) .. note, "critical")
    end
  end)
end)
