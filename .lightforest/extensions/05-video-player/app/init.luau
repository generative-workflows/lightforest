local app = require("@app/runtime")
local icons = require("@app/icons")
local time = require("@app/time")
local ui = require("@app/ui")
local plots = require("@app/ui/plots")
local timeline = require("@app/ui/timeline")
local image = require("@media/image")
local video = require("@media/video")

local function createPlayer(view: ui.ViewHandle, source: buffer): ui.View
    local clip = video.reader(source):intoIndexed()
    local last = #clip
    local span = math.max(last - 1, 1)
    local _, finish = clip:timestamp(last)
    local duration = assert(finish)
    local surface = ui.surface()
    local frame, loop = 1, true
    local cancel: time.Cancel? = nil
    surface:present(clip:frame(frame))

    local function startTime(index: number): number
        local start = clip:timestamp(index)
        return assert(start)
    end

    local function show(index: number): ()
        if frame == index then return end
        surface:present(clip:frame(index))
        frame = index
    end

    local function pause(): ()
        if cancel then cancel() end
        cancel = nil
    end

    local function play(): ()
        if frame == last then show(1) end
        local lastUpdate = time.now()
        local origin = lastUpdate - startTime(frame)
        cancel = time.onFrame(function(now)
            local elapsed = now - origin
            local index = frame
            if elapsed >= duration then
                if not loop then
                    show(last)
                    pause()
                    view:notify()
                    return
                end
                elapsed %= duration
                origin = now - elapsed
                index = 1
            end
            -- Skip missed pictures and present only the one due now.
            while index < last and startTime(index + 1) <= elapsed do
                index += 1
            end
            show(index)

            -- The surface repaints independently. Only the controls need a rebuild.
            if now - lastUpdate >= 0.1 then
                lastUpdate = now
                view:notify()
            end
        end)
    end

    local function action(name: timeline.PlaybackAction): ()
        if name == "toggle" then
            if cancel then
                pause()
            else
                play()
            end
        else
            pause()
            if name == "first" then
                show(1)
            elseif name == "last" then
                show(last)
            elseif name == "previous" then
                show(math.max(1, frame - 1))
            else
                show(math.min(last, frame + 1))
            end
        end
        ui.notify()
    end

    local function seek(event: ui.ValueEvent): ()
        pause()
        show(1 + math.round(event.value * (last - 1)))
        ui.notify()
    end

    local function build(): ui.Element
        return ui.column({
            ui.image(surface, {
                id = "picture", width = "full", height = "full", flex = 1, overflowY = "hidden",
                onClick = function() action("toggle") end,
            }),
            plots.mediaPlayhead { id = "seek", value = (frame - 1) / span, onValueChange = seek },
            ui.row({
                timeline.playbackControls { id = "transport", playing = cancel ~= nil, onAction = action },
                ui.column({}, { flex = 1 }),
                ui.elapsedTime(if frame == last then duration else startTime(frame)),
                ui.caption(" / "),
                ui.elapsedTime(duration),
                ui.column({}, { flex = 1 }),
                timeline.playbackMode {
                    id = "mode",
                    loop = loop,
                    onChange = function(value)
                        loop = value
                        ui.notify()
                    end,
                },
            }, { id = "toolbar", height = 36, flex = "none", overflowX = "scroll" }),
        }, { width = "full", height = "full" })
    end
    return { build = build, dispose = pause }
end

-- Generate a six-second clip in memory so the example needs no file access.
local function makeSample(): buffer
    local width, height, horizon = 384, 216, 133
    local stride = width * 3
    local pixels = buffer.create(stride * height)
    local rgb = string.char

    local function line(y: number, left: number, right: number, color: string): ()
        local x = math.max(0, math.round(left))
        local count = math.min(width, math.round(right)) - x
        if count > 0 then
            buffer.writestring(pixels, y * stride + x * 3, string.rep(color, count))
        end
    end

    -- Sunset and three ridges, drawn once.
    for y = 0, horizon - 1 do
        local t = y / horizon
        line(y, 0, width, rgb(math.min(255, 69 + 245 * t), 58 + 119 * t, 143 + 76 * t - 121 * t * t))
        if y >= 68 then
            local radius = math.sqrt(38 ^ 2 - (y - 106) ^ 2)
            line(y, 252 - radius, 252 + radius, rgb(255, 237, 163))
        end
    end
    for layer, color in { rgb(181, 89, 123), rgb(97, 65, 118), rgb(39, 40, 79) } do
        for x = 0, width - 1 do
            local u = x + 71 * layer
            local ridge = 10 * math.sin(u / 29) + 5 * math.sin(u / 11) + 2 * math.cos(u / 4)
            local top = horizon - math.abs(x - 252) * 0.32 - ridge + 19 * (layer - 1)
            for y = math.round(top), horizon - 1 do line(y, x, x + 1, color) end
        end
    end

    -- Reflect the shore in darker water, then shift each row as the waves pass.
    local water = buffer.create((height - horizon) * stride)
    for y = 0, height - horizon - 1 do
        for i = 0, stride - 1 do
            local value = buffer.readu8(pixels, (horizon - y - 1) * stride + i)
            buffer.writeu8(water, y * stride + i, value * (0.85 - y / 230) + (i % 3) * 11)
        end
    end

    local writer = video.writer("ffv1", 24)
    for frame = 0, 143 do
        local t = frame / 144
        local phase = t * math.pi * 2
        for y = 0, height - horizon - 1 do
            local wave = math.sin(y * 1.7 + phase * 2) + math.sin(y * 0.4 - phase * 3)
            local shift = 3 * math.round(wave * (2 + y / 6))
            local row = (horizon + y) * stride
            buffer.copy(pixels, row, water, y * stride, stride)
            local source = y * stride + math.max(0, -shift)
            buffer.copy(pixels, row + math.max(0, shift), water, source, stride - math.abs(shift))
        end

        local x = math.floor((t + 0.32) % 1 * (width + 100)) - 50
        local y = 170 + math.round(1.5 * math.sin(phase * 4))
        for i = 0, 31 do
            line(y - 3 - i, x - 17 + i / 2, x, rgb(255, 225, 173))
            line(y - 3 - i, x + 1, x + 13 - i * 0.46, rgb(235, 114, 86))
        end
        for i = 0, 4 do line(y + i, x - 21 + i, x + 21 - i * 2, rgb(34, 31, 69)) end
        for i = 0, 12 do
            local center = x + 4 * math.sin(phase * 3 + i * 8)
            line(y + 6 + i * 2, center - 16 + i, center + 13 - i, rgb(184, 110, 125))
        end
        writer:write(image.fromBuffer(pixels, width, height, "rgb8"))
    end

    return writer:finish()
end

local function init(): ()
    -- Share the encoded bytes. Each open view has its own decoder and controls.
    local sample: buffer? = nil
    app.registerView {
        id = "video-player",
        name = "Video Player",
        description = "Click the picture to play or pause. Drag the playhead to scrub.",
        icon = icons.tabler.play,
        create = function(view: ui.ViewHandle): ui.View
            local source = sample or makeSample()
            sample = source
            return createPlayer(view, source)
        end,
    }
end

return { init = init }
