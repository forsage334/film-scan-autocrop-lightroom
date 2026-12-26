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

-- Neither the log nor the progress bar is worth stopping a run for.
local function log(text) LrTasks.pcall(function() logger:info(text) end) end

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
-- Scan files are much bigger than previews: analyse fewer of them at the same time.
local FILE_THREADS = 4
-- File types the engine can read without Lightroom's help.
local READABLE = { jpg = true, jpeg = true, jpe = true, tif = true, tiff = true, png = true }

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

local function fileName(photo)
  local ok, name = LrTasks.pcall(function() return photo:getFormattedMetadata("fileName") end)
  return ok and name or "?"
end

-- Path of the photo's own file if the engine can read it, otherwise nil.
local function readableFile(photo)
  local path = Orientation.try(photo, "path")
  if type(path) ~= "string" then return nil end
  local ext = path:match("%.(%w+)$")
  if not (ext and READABLE[ext:lower()]) then return nil end
  return LrFileUtils.exists(path) == "file" and path or nil
end

-- Lets Lightroom render small previews. Returns the images and the photos that failed.
local function renderPreviews(photos, folder, advance, canceled)
  LrFileUtils.createAllDirectories(folder)
  local session = LrExportSession {
    photosToExport = photos,
    exportSettings = {
      LR_format = "JPEG",
      LR_jpeg_quality = 0.8,
      LR_jpeg_useLimitSize = false,
      LR_export_bitDepth = 8,
      LR_export_colorSpace = "sRGB",
      LR_export_destinationType = "specificFolder",
      LR_export_destinationPathPrefix = folder,
      LR_export_useSubfolder = false,
      LR_export_postProcessing = "doNothing",
      LR_collisionHandling = "rename",
      LR_reimportExportedPhoto = false,
      LR_size_doConstrain = true,
      LR_size_doNotEnlarge = true,
      LR_size_maxWidth = PREVIEW_SIZE,
      LR_size_maxHeight = PREVIEW_SIZE,
      LR_size_resizeType = "longEdge",
      LR_size_units = "pixels",
      LR_size_resolution = 240,
      LR_size_resolutionUnits = "inch",
      LR_outputSharpeningOn = false,
      LR_useWatermark = false,
      LR_minimizeEmbeddedMetadata = true,
      LR_metadata_keywordOptions = "flat",
    },
  }
  local images, failed = {}, {}
  for _, rendition in session:renditions() do
    if canceled() then break end
    local ok, pathOrMessage = rendition:waitForRender()
    local photo = rendition.photo
    if ok then
      images[#images + 1] = { id = tostring(photo.localIdentifier), path = pathOrMessage }
    else
      log(fileName(photo) .. " could not be rendered: " .. tostring(pathOrMessage))
      failed[#failed + 1] = photo
    end
    advance(1)
  end
  return images, failed
end

-- Runs the engine in small batches so that progress shows and the run can be cancelled.
-- Returns the results keyed by photo id, and the last engine error if there was one.
local function detectAll(images, options, workDir, tag, threads, advance, canceled)
  local results, engineError = {}, nil
  for first = 1, #images, CHUNK do
    if canceled() then break end
    local chunk = {}
    for i = first, math.min(first + CHUNK - 1, #images) do chunk[#chunk + 1] = images[i] end
    local r, err = Engine.detect(chunk, options, workDir, tag .. first, threads)
    if r then
      for id, v in pairs(r) do results[id] = v end
    else
      engineError = err
      log("engine: " .. tostring(err))
    end
    advance(#chunk)
  end
  return results, engineError
end

local function engineOptions(settings)
  if settings.scanType ~= "film" then
    return {
      mode = "print",
      paper_border = settings.removePaperBorder and true or false,
      margin = -(settings.printTrimPercent or 0) / 100,
    }
  end
  local options = { mode = "film", margin = -(settings.trimPercent or 0) / 100, use_sprockets = false }
  -- "Automatic": 35 mm film. The sprocket holes give the size and place of the frame where
  -- they are visible; otherwise 3:2 is assumed. A fixed ratio other than 3:2 switches the holes off.
  if settings.aspect == "auto" then
    options.aspect = 1.5
    options.use_sprockets = true
  elseif type(settings.aspect) == "number" then
    options.aspect = settings.aspect
    options.use_sprockets = math.abs(settings.aspect - 1.5) < 1e-6
  end
  return options
end

-- state: filled in as the run goes, so that the caller can put crops back if the run fails
-- (state.restore, state.cleanup) and say what it was doing (state.step).
local function run(context, state)
  local function step(text)
    state.step = text
    log("step: " .. text)
  end

  step("looking at the selected photos")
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

  step("preparing the run")
  local missing = Engine.missing()
  if missing then
    LrDialogs.message("AutoCrop", missing, "critical")
    return
  end
  local settings = Settings.load()
  local isPrint = settings.scanType ~= "film"
  local options = engineOptions(settings)
  local total = #photos

  local progress = LrProgressScope { title = "AutoCrop", functionContext = context }
  LrTasks.pcall(function() progress:setCancelable(true) end)
  local function canceled() return progress:isCanceled() end
  local function caption(text) LrTasks.pcall(function() progress:setCaption(text) end) end
  -- `advance` functions count photos through one stage of the run
  local function stage(text, from, to, count)
    local done = 0
    caption(string.format("%s (0/%d)", text, count))
    return function(n)
      done = done + n
      LrTasks.pcall(function() progress:setPortionComplete(from + (to - from) * done / math.max(count, 1), 1) end)
      caption(string.format("%s (%d/%d)", text, done, count))
    end
  end
  local function finish() LrTasks.pcall(function() progress:done() end) end

  LrTasks.pcall(cleanStaleTemp)
  local workDir = LrPathUtils.child(LrPathUtils.getStandardFilePath("temp"), "autocrop-" .. tostring(os.time()))
  LrFileUtils.createAllDirectories(workDir)
  local function cleanup() LrFileUtils.delete(workDir) end
  state.cleanup = cleanup

  log("AutoCrop " .. Version .. " started on " .. #photos .. " photo(s), scan type " .. (isPrint and "print" or "film"))

  -- The crops before the run, to put them back where nothing is changed and for "Restore".
  step("reading the current crops")
  local original = {}
  for _, p in ipairs(photos) do original[p.localIdentifier] = currentCrop(p) end

  local function restore()
    if state.restore then state.restore() end
    state.restore = nil
  end

  -- Detections by photo id. `fromFile` marks those made on the scan file itself.
  local results, fromFile, failed = {}, {}, {}
  local wasReset = {}                 -- photos whose crop was taken off for the previews
  local problem                       -- last error worth telling

  -- Analyses the photos' own files. Returns the photos that this did not work for.
  local function detectFiles(list, tag, from, to)
    local images, rest, byId = {}, {}, {}
    for _, p in ipairs(list) do
      local path = readableFile(p)
      if path then
        local id = tostring(p.localIdentifier)
        images[#images + 1] = { id = id, path = path }
        byId[id] = p
      else
        rest[#rest + 1] = p
      end
    end
    if #images == 0 then return rest end
    local r, err = detectAll(images, options, workDir, tag, FILE_THREADS,
      stage("Reading scans", from, to, #images), canceled)
    problem = err or problem
    for _, image in ipairs(images) do
      local d = r[image.id]
      if d and d.ok then
        results[image.id] = d
        fromFile[image.id] = true
      else
        if d then log(image.path .. " could not be read directly: " .. tostring(d.error)) end
        rest[#rest + 1] = byId[image.id]
      end
    end
    return rest
  end

  -- 1. Prints: read the scan files themselves. That needs no preview and leaves existing crops
  -- alone. Only what the engine cannot read goes through Lightroom.
  local toRender = photos
  if isPrint then
    step("reading the scan files")
    toRender = detectFiles(photos, "file-", 0, 0.9)
  end

  -- 2. Previews rendered by Lightroom.
  if #toRender > 0 and not canceled() then
    local from = isPrint and 0.9 or 0
    -- Show the full frame so the previews are uncropped. Only photos that actually have a crop
    -- are touched: every write makes Lightroom update the photo's metadata (XMP) again.
    step("resetting existing crops for the previews")
    local changed = {}
    for _, p in ipairs(toRender) do
      if not CropMath.isFullFrame(original[p.localIdentifier]) then
        changed[#changed + 1] = p
        wasReset[p.localIdentifier] = true
      end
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

    step("rendering previews")
    local ok, images, notRendered = LrTasks.pcall(renderPreviews, toRender,
      LrPathUtils.child(workDir, "previews"),
      stage("Rendering previews", from, from + (1 - from) / 2, #toRender), canceled)
    if ok then
      failed = notRendered
      step("detecting the picture in the previews")
      local r, err = detectAll(images, options, workDir, "preview-", nil,
        stage(isPrint and "Finding edges" or "Detecting frames", from + (1 - from) / 2, 1, #images), canceled)
      problem = err or problem
      for id, d in pairs(r) do results[id] = d end
    else
      -- Lightroom could not make the previews at all: use the files where that is possible.
      problem = "Lightroom could not render previews: " .. tostring(images)
      log(problem)
      if isPrint then
        failed = toRender
      else
        step("reading the scan files")
        failed = detectFiles(toRender, "file-", 0.5, 1)
      end
    end
  end

  if canceled() then
    restore()
    cleanup()
    finish()
    return
  end
  if next(results) == nil then
    restore()
    cleanup()
    finish()
    LrDialogs.message("AutoCrop", problem or "No photo could be analysed.", "critical")
    return
  end

  -- 3. Apply crops in one undoable step.
  -- flagged: cropped but uncertain. noFrame: analysed, but nothing usable found (keeps its crop).
  -- clean: a print scan without any white edge. unreadable: could not be rendered or analysed.
  -- mirrored: not supported. refused: Lightroom did not accept the crop.
  local applied, flagged, noFrame, clean, unreadable, refused = 0, {}, {}, {}, {}, {}
  local toRestore, mirrored, appliedPhotos = {}, {}, {}
  local isFailed = {}
  for _, p in ipairs(failed) do isFailed[p.localIdentifier] = true end

  step("applying the crops")
  write(catalog, "AutoCrop", function()
    local flagKeyword, alreadyFlagged = nil, {}
    if settings.flagLowConfidence then
      local ok, keyword = LrTasks.pcall(function()
        return catalog:createKeyword(FLAG_KEYWORD, {}, false, nil, true)
      end)
      if ok and keyword then
        flagKeyword = keyword
        for _, p in ipairs(flagKeyword:getPhotos()) do alreadyFlagged[p.localIdentifier] = true end
      else
        log("keyword not available: " .. tostring(keyword))
      end
    end
    local function tag(photo)
      if flagKeyword and not alreadyFlagged[photo.localIdentifier] then photo:addKeyword(flagKeyword) end
    end
    local function untag(photo)
      if flagKeyword and alreadyFlagged[photo.localIdentifier] then photo:removeKeyword(flagKeyword) end
    end
    for _, photo in ipairs(photos) do
      local id = tostring(photo.localIdentifier)
      local r = results[id]
      if isFailed[photo.localIdentifier] or not (r and r.ok) then
        log(fileName(photo) .. " could not be analysed: " .. tostring(r and r.error or problem))
        unreadable[#unreadable + 1] = photo
        toRestore[#toRestore + 1] = photo
      elseif r.clean then
        log(fileName(photo) .. " has no white edge: crop left as it was")
        clean[#clean + 1] = photo
        toRestore[#toRestore + 1] = photo
        untag(photo)
      elseif r.confidence < MIN_CONFIDENCE then
        log(string.format("%s no usable frame (conf=%.2f): crop left as it was", fileName(photo), r.confidence))
        noFrame[#noFrame + 1] = photo
        toRestore[#toRestore + 1] = photo
        tag(photo)
      else
        local orientation, orientationInfo = Orientation.resolve(photo)
        if orientation == "unsupported" then
          log(fileName(photo) .. " is mirrored: skipped [" .. orientationInfo .. "]")
          mirrored[#mirrored + 1] = photo
          toRestore[#toRestore + 1] = photo
        else
          -- Crops are stored in the unrotated frame of the file. A preview shows the photo as
          -- it is rotated in Lightroom, the file itself is already in that frame.
          if fromFile[id] then orientation = "AB" end
          local dev = CropMath.toDevelopSettings(r, orientation)
          log(string.format("%s source=%s orientation=%s [%s] engine cx=%.3f cy=%.3f w=%.3f h=%.3f angle=%.2f conf=%.2f -> L=%.3f T=%.3f R=%.3f B=%.3f A=%.2f",
            fileName(photo), fromFile[id] and "file" or "preview", orientation, orientationInfo,
            r.cx, r.cy, r.w, r.h, r.angle, r.confidence,
            dev.CropLeft, dev.CropTop, dev.CropRight, dev.CropBottom, dev.CropAngle))
          local ok, err = LrTasks.pcall(function() photo:applyDevelopSettings(dev) end)
          if ok then
            applied = applied + 1
            appliedPhotos[#appliedPhotos + 1] = photo
            if r.confidence < 0.5 then
              flagged[#flagged + 1] = photo
              tag(photo)
            else
              untag(photo)
            end
          else
            problem = tostring(err)
            log(fileName(photo) .. " crop refused: " .. problem)
            refused[#refused + 1] = photo
            toRestore[#toRestore + 1] = photo
          end
        end
      end
    end
    for _, p in ipairs(toRestore) do
      if wasReset[p.localIdentifier] then p:applyDevelopSettings(original[p.localIdentifier]) end
    end
  end)
  state.restore = nil   -- the crops are final from here on

  -- remember what the photos looked like before, so the run can be taken back
  step("remembering the earlier crops")
  local items = {}
  for _, p in ipairs(appliedPhotos) do
    local uuid = Orientation.try(p, "uuid")
    if uuid then items[#items + 1] = { uuid = uuid, crop = original[p.localIdentifier] } end
  end
  local canRestore = true
  if #items > 0 then
    local ok, err = LrTasks.pcall(LastRun.save, items)
    if not ok then
      canRestore = false
      log("earlier crops not saved: " .. tostring(err))
    end
  end

  step("showing the result")
  LrTasks.pcall(cleanup)
  finish()

  local function names(list)
    local out = {}
    for i, p in ipairs(list) do
      if i > 25 then
        out[#out + 1] = string.format("… and %d more", #list - 25)
        break
      end
      out[#out + 1] = fileName(p)
    end
    return table.concat(out, "\n")
  end

  local msg = string.format("Cropped %d of %d photos.", applied, total)
  local parts = {}
  local tagged = settings.flagLowConfidence and (" (tagged “" .. FLAG_KEYWORD .. "”)") or ""
  if #flagged > 0 then
    parts[#parts + 1] = string.format("Not sure about %d photo(s)%s:\n%s", #flagged, tagged, names(flagged))
  end
  if #clean > 0 then
    parts[#parts + 1] = string.format("%d photo(s) have no white edge to remove and were left as they are:\n%s", #clean, names(clean))
  end
  if #noFrame > 0 then
    parts[#parts + 1] = string.format("Found no clear %s in %d photo(s); they kept their previous crop%s:\n%s",
      isPrint and "picture edges" or "frame", #noFrame, tagged, names(noFrame))
  end
  if #unreadable > 0 then
    parts[#parts + 1] = string.format("Could not read %d photo(s) (offline, missing or damaged file?); they kept their previous crop:\n%s",
      #unreadable, names(unreadable))
  end
  if #refused > 0 then
    parts[#parts + 1] = string.format("Lightroom did not accept the crop for %d photo(s):\n%s", #refused, names(refused))
  end
  if problem and #unreadable + #refused > 0 then
    parts[#parts + 1] = "Reason: " .. problem
  end
  if #mirrored > 0 then
    parts[#parts + 1] = string.format("Skipped %d mirrored photo(s), which are not supported yet:\n%s", #mirrored, names(mirrored))
  end
  if videos > 0 then
    parts[#parts + 1] = string.format("Left out %d video(s).", videos)
  end
  if not canRestore then
    parts[#parts + 1] = "“Restore crops from before the last run” is not available for this run. Edit > Undo works."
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
      log("run failed while " .. tostring(state.step) .. ": " .. tostring(err))
      -- put back the crops that were reset for the previews, and remove the temp folder
      local note = ""
      if state.restore then
        if LrTasks.pcall(state.restore) then
          note = "\n\nThe crops your photos had before the run were put back."
        else
          note = "\n\nThe crops your photos had before the run could not be put back automatically. Use Edit > Undo."
        end
      end
      if state.cleanup then LrTasks.pcall(state.cleanup) end
      LrDialogs.message("AutoCrop",
        "Stopped while " .. tostring(state.step or "starting") .. ".\n\n" .. tostring(err) .. note
          .. "\n\nAutoCrop " .. Version, "critical")
    end
  end)
end)
