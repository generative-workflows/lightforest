local app = require("@app/runtime")
local icons = require("@app/icons")
local time = require("@app/time")
local ui = require("@app/ui")
local controls = require("@app/ui/controls")
local timeline = require("@app/ui/timeline")

local frames, fps, headerWidth = 480, 24, 120

-- Synthetic preview data, shared read-only across views.
local peaks = table.create(960, 0)
for i = 1, #peaks do
    peaks[i] = (0.4 + 0.6 * math.abs(math.sin(i * 0.13))) * math.exp(-(i % 48) / 30)
end
table.freeze(peaks)

local function createTimeline(view: ui.ViewHandle): ui.View
    local visible: ui.Interval = { start = 0, span = 1 }
    local range: timeline.PlaybackRange = { start = 24, finish = 456 }
    local frame, selected, active = 144, "opening", "Picture"
    local seconds, loop = true, false
    local cancel: time.Cancel? = nil
    local muted: { [string]: boolean } = {}
    local keys: {timeline.Key} = {
        { frame = 32, value = 0.25 }, { frame = 150, value = 0.85 },
        { frame = 280, value = 0.35 }, { frame = 430, value = 0.65 },
    }
    local clips: { [string]: timeline.Clip } = {
        opening = { start = 24, length = 180, fadeIn = 18, sourceLength = 400, offset = 25 },
        ending = { start = 224, length = 220, fadeOut = 36, sourceLength = 320, offset = 20 },
        title = { start = 70, length = 110 },
        beat = { start = 24, length = 432, sourceLength = 960, offset = 128 },
        voice = { start = 144, length = 192, sourceLength = 960, offset = 28 },
    }

    local function navigate(e: ui.IntervalEvent): ()
        visible = e.interval
        ui.notify()
    end

    local function pause(): ()
        if cancel then cancel() end
        cancel = nil
    end

    local function play(): ()
        if frame < range.start or frame >= range.finish - 1 then frame = range.start end
        local start, first = time.now(), frame
        cancel = time.onFrame(function(now)
            local nextFrame = first + math.floor((now - start) * fps)
            if nextFrame >= range.finish then
                if loop then
                    nextFrame = range.start + (nextFrame - range.start) % (range.finish - range.start)
                else
                    frame = range.finish - 1
                    pause()
                    view:notify()
                    return
                end
            end
            if nextFrame ~= frame then
                frame = nextFrame
                view:notify()
            end
        end)
    end

    local function seek(e: ui.ValueEvent): ()
        pause()
        frame = math.round(e.value * frames)
        ui.notify()
    end

    local function edit(e: timeline.ClipEvent): ()
        selected = e.id
        clips[e.id] = e.clip
        ui.notify()
    end

    local function action(name: timeline.PlaybackAction): ()
        if name == "toggle" then
            if cancel then pause() else play() end
            ui.notify()
            return
        end
        pause()
        if name == "first" then frame = range.start
        elseif name == "last" then frame = range.finish - 1
        else
            local nextFrame = frame + (if name == "next" then 1 else -1)
            if loop and nextFrame == range.finish then nextFrame = range.start
            elseif loop and nextFrame == range.start - 1 then nextFrame = range.finish - 1 end
            frame = math.clamp(nextFrame, range.start, range.finish - 1)
        end
        ui.notify()
    end

    local function item(id: string, text: string, color: number, wave: boolean?): timeline.ClipItem
        return {
            id = id, text = text, color = color, clip = clips[id],
            selected = selected == id, peaks = if wave then peaks else nil,
        }
    end

    local function track(name: string, color: number, items: {timeline.ClipItem}, extra: ui.Element?): ui.Element
        return ui.row({
            timeline.trackHeader {
                id = name, text = name, color = color, width = headerWidth, selected = active == name,
                onSelect = function(id) active = id; ui.notify() end,
                muted = muted[name], onMuteChange = function(v) muted[name] = v; ui.notify() end,
            },
            timeline.trackLane {
                id = name .. "/lane", flex = 1, height = "full", frames = frames, value = frame / frames,
                interval = visible, onIntervalChange = navigate, snap = 3, onClipChange = edit,
                clips = items, children = if extra then { extra } else nil,
            },
        }, { width = "full", height = 64, flex = "none" })
    end

    local function fade(left: boolean): ui.Element
        local id, c = selected, clips[selected]
        local label = if left then "Fade in" else "Fade out"
        local n = if left then c.fadeIn or 0 else c.fadeOut or 0
        local limit = c.length - (if left then c.fadeOut or 0 else c.fadeIn or 0)
        return controls.slider {
            id = id .. "/" .. label, value = n, max = math.max(limit, 1), flex = 1,
            readout = label .. "  " .. tostring(n),
            onValueChange = function(e)
                local nextClip = table.clone(c)
                local count = math.min(math.round(e.value), limit)
                if left then nextClip.fadeIn = count else nextClip.fadeOut = count end
                clips[id] = nextClip
                ui.notify()
            end,
        }
    end

    local function build(): ui.Element
        local rate = if seconds then fps else nil
        local automation = timeline.keyLane {
            id = "opacity", interval = visible, frames = frames, keys = keys, color = 0xe3fba0,
            onKeyChange = function(e) keys[e.index] = e.key; ui.notify() end,
        }
        local tracks = {
            track("Picture", 0x93c5fd, { item("opening", "Opening", 0x93c5fd), item("ending", "Closing", 0x93c5fd) }),
            track("Titles", 0xf6c065, { item("title", "Title", 0xf6c065) }),
            track("Opacity", 0xe3fba0, {}, automation),
            track("Beat", 0x2dd4bf, { item("beat", "Pulse", 0x2dd4bf, true) }),
            track("Voice", 0xc084fc, { item("voice", "Narration", 0xc084fc, true) }),
        }
        return ui.column({
            ui.row({
                timeline.playbackControls { id = "transport", playing = cancel ~= nil, onAction = action },
                timeline.timecode { id = "clock", frames = frames, frameRate = rate, value = frame / frames, onValueChange = seek },
                timeline.playbackMode { id = "mode", loop = loop, onChange = function(v) loop = v; ui.notify() end },
                timeline.rulerUnits { id = "units", seconds = seconds, onChange = function(v) seconds = v; ui.notify() end },
                timeline.inOutReadout { range = range, frameRate = rate },
            }, { id = "toolbar", overflowX = "scroll", height = 36, flex = "none" }),
            timeline.playbackRange {
                id = "range", frames = frames, range = range,
                onRangeChange = function(e) pause(); range = e.range; ui.notify() end,
            },
            ui.row({
                ui.button {
                    id = "fit", text = "Fit", width = headerWidth, flex = "none",
                    onClick = function() visible = { start = 0, span = 1 }; ui.notify() end,
                },
                timeline.ruler {
                    id = "ruler", interval = visible, frames = frames, frameRate = rate, flex = 1,
                    value = frame / frames, onValueChange = seek, onIntervalChange = navigate,
                },
            }, { height = 36, flex = "none" }),
            -- The content fits horizontally. Enabling both axes keeps GPUI
            -- from converting a sideways pan into a vertical scroll.
            ui.column(tracks, { id = "tracks", width = "full", flex = 1, overflowX = "scroll", overflowY = "scroll" }),
            ui.row({ ui.label(selected, { width = headerWidth, flex = "none" }), fade(true), fade(false) }, { flex = "none" }),
            ui.caption("Scroll the ruler to zoom · Alt-drag to pan or slip · Shift skips snapping · 24 fps"),
        }, { width = "full", height = "full" })
    end
    return { build = build, dispose = pause }
end

local function init(): ()
    app.registerView {
        id = "timeline",
        name = "Timeline",
        description = "Arrange clips and play the selected range.",
        icon = icons.tabler.play,
        create = createTimeline,
    }
end

return { init = init }
