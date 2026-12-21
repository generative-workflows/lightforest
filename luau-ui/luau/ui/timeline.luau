local types = require("./internal/types")
local value = require("./internal/value")
local signal = require("./signal")
local clip = require("./clip")

type Element = types.Element
type Layer = Element | types.Positioned
type Native = clip.Native & {
    read stack: ({ read [number]: Layer }, types.Props?) -> Element,
    read transportButton: (types.Icon, boolean, types.Props) -> Element,
    read inOutReadout: (string, string, types.Props) -> Element,
    read timeReadout: (string, types.Props?) -> Element,
    read playhead: (types.LineProps) -> Element,
    read timeScale: (types.TimeScaleProps) -> Element,
    read trackGrid: (types.TrackGridProps) -> Element,
    read trackHeading: (types.TrackHeadingProps) -> Element,
    read choiceTab: (string, boolean, types.Props) -> Element,
}
local timeline = {}
local bounds: { [types.Target]: types.Bounds } = setmetatable({}, { __mode = "k" })

local function measure(event: types.BoundsEvent): ()
    bounds[event.currentTarget] = event.bounds
end

local function formatFrame(frame: number, rate: number?, clock: boolean): string
    if not rate then return tostring(frame) end
    assert(rate > 0 and rate % 1 == 0, "expected a positive integer frame rate")
    local seconds = math.floor(frame / rate)
    local digits = math.max(2, #tostring(rate - 1))
    local suffix = string.format("%0" .. digits .. "d", frame % rate)
    if not clock then return tostring(seconds) .. ":" .. suffix end
    return string.format("%02d:%02d:%02d:", math.floor(seconds / 3600), math.floor(seconds / 60) % 60, seconds % 60) .. suffix
end

local function divisions(count: number?): number
    local n = count or 8
    assert(n % 1 == 0 and n >= 1 and n <= 256, "expected 1 to 256 divisions")
    return n
end

function timeline.playhead(native: Native, props: types.TimelinePlayheadProps): Element
    local view = signal.interval(props.interval)
    assert(math.abs(props.value) < math.huge, "expected a finite playhead")
    local x = (props.value - view.start) / view.span
    if x < 0 or x > 1 then
        return native.column({}, { width = props.width or "full", height = props.height or "full", flex = props.flex })
    end
    return native.playhead {
        value = x, cap = props.cap, width = props.width, height = props.height, flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY,
    }
end

function timeline.ruler(native: Native, props: types.TimelineRulerProps): Element
    local view = signal.interval(props.interval)
    local count, frames = divisions(props.divisions), props.frames
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local labels = {}
    for i = 0, count - 1 do
        local frame = math.round((view.start + view.span * i / count) * frames)
        table.insert(labels, formatFrame(frame, props.frameRate, false))
    end
    local listeners = signal.controls(props, view, props.onIntervalChange, props, true)
    return native.stack({
        native.timeScale { labels = labels, height = "full" },
        timeline.playhead(native, { value = props.value, interval = view, cap = true }),
    }, {
        id = props.id, height = props.height or 32, width = props.width or "full", flex = props.flex or "none",
        overflowX = props.overflowX, overflowY = props.overflowY,
        onBounds = listeners.onBounds, onWheel = listeners.onWheel, onDrag = listeners.onDrag,
        dragStart = "immediate",
    })
end

function timeline.lane(native: Native, props: types.TrackLaneProps): Element
    local view = signal.interval(props.interval)
    local frames = props.frames
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local content: {Layer} = {}
    for _, item in props.clips or {} do
        local block = clip.block(native, {
            id = item.id, text = item.text, color = item.color, selected = item.selected,
            clip = item.clip, peaks = item.peaks, locked = item.locked,
            frames = frames, interval = view, snap = props.snap, onClipChange = props.onClipChange,
        })
        table.insert(content, { child = block, insets = { left = 0, top = 2, right = 0, bottom = 2 } })
    end
    for _, child in props.children or {} do table.insert(content, child) end
    local grid = native.trackGrid {
        divisions = divisions(props.divisions),
        content = if #content > 0 then native.stack(content, {width = "full", height = "full"}) else nil,
    }
    local layers: {Layer} = { grid }
    if props.value ~= nil then
        table.insert(layers, timeline.playhead(native, { value = props.value, interval = view }))
    end
    local change = props.onIntervalChange
    local function wheel(event: types.WheelEvent): ()
        local frame = bounds[event.currentTarget]
        if frame and frame.width > 0 and change then signal.panWheel(event, frame.width, view, change) end
    end
    -- Leave vertical wheel events to the enclosing native scroll container.
    return native.stack(layers, {
        id = props.id, width = props.width or "full", height = props.height or 56, flex = props.flex or "none",
        overflowX = "clip", overflowY = "clip",
        onWheel = if change then wheel else nil, onBounds = if change then measure else nil,
    })
end

function timeline.header(native: Native, props: types.TrackHeaderProps): Element
    local select, mute = props.onSelect, props.onMuteChange
    assert(type(select) == "function", "expected an onSelect function")
    local children = {
        native.trackHeading {
            id = props.id, text = props.text, selected = props.selected, color = props.color,
            flex = 1, onClick = function(id) select(id) end,
        },
    }
    if mute then
        local muted = props.muted == true
        table.insert(children, native.choiceTab("M", muted, {
            id = props.id .. "/mute", flex = "none", height = "full",
            onClick = function() mute(not muted) end,
        }))
    end
    return native.row(children, {
        width = props.width, height = props.height or "full", flex = props.flex or "none",
    })
end

type KeyDrag = {
    index: number, initial: types.Key, first: number, last: number,
    framesPerPixel: number, height: number,
}
local keyDrags: { [types.Gesture]: KeyDrag } = setmetatable({}, { __mode = "k" })

-- Keys are in ascending frame order. Keep one neighbor beyond either edge.
local function upperBound(keys: {types.Key}, frame: number): number
    local lo, hi = 1, #keys + 1
    while lo < hi do
        local mid = math.floor((lo + hi) / 2)
        if keys[mid].frame <= frame then lo = mid + 1 else hi = mid end
    end
    return lo
end

function timeline.keyValueAt(keys: {types.Key}, frame: number, hold: boolean?): number?
    local index = upperBound(keys, frame)
    if index == 1 then return if keys[1] then keys[1].value else nil end
    local a, b = keys[index - 1], keys[index]
    if hold or not b then return a.value end
    return a.value + (b.value - a.value) * (frame - a.frame) / (b.frame - a.frame)
end

function timeline.keyLane(curve: (types.KeyCurveProps) -> types.Element, props: types.KeyLaneProps): types.Element
    local keys, frames, view = props.keys, props.frames, signal.interval(props.interval)
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local start, span = view.start * frames, view.span * frames
    local first = math.max(1, upperBound(keys, start) - 1)
    local last = math.min(#keys, upperBound(keys, start + span))
    local points: {types.Point} = {}
    for i = first, last do
        local key = keys[i]
        assert(key.frame % 1 == 0 and key.frame >= 0 and key.frame <= frames
            and (i == 1 or key.frame > keys[i - 1].frame), "expected increasing key frames")
        assert(key.value >= 0 and key.value <= 1, "expected a key value in 0–1")
        table.insert(points, { x = (key.frame - start) / span, y = key.value })
    end
    local change = props.onKeyChange
    assert(type(change) == "function", "expected an onKeyChange function")
    local function drag(event: types.DragEvent): ()
        local gesture = event.gesture
        if event.phase == "start" then
            local b = bounds[event.currentTarget]
            if not b or b.width <= 0 or b.height <= 0 then return end
            local distance, index = 10, nil
            for i, p in points do
                local dx = event.origin.x - b.x - p.x * b.width
                local dy = event.origin.y - b.y - (1 - p.y) * b.height
                local d = math.abs(dx) + math.abs(dy)
                if d <= distance then distance, index = d, first + i - 1 end
            end
            if not index then return end
            keyDrags[gesture] = {
                initial = table.clone(keys[index]), index = index,
                first = if index > 1 then keys[index - 1].frame + 1 else 0,
                last = if index < #keys then keys[index + 1].frame - 1 else frames,
                framesPerPixel = span / b.width, height = b.height,
            }
        end
        local state = keyDrags[gesture]
        if not state then return end
        local key = table.clone(state.initial)
        if event.phase == "update" or event.phase == "end" then
            local dx = event.position.x - event.origin.x
            key.frame = math.clamp(key.frame + math.round(dx * state.framesPerPixel), state.first, state.last)
            key.value = math.clamp(key.value - (event.position.y - event.origin.y) / state.height, 0, 1)
        end
        if event.phase == "end" or event.phase == "cancel" then keyDrags[gesture] = nil end
        change({ id = event.id, phase = event.phase, index = state.index, key = key })
    end
    return curve {
        id = props.id, color = props.color, points = points, onBounds = measure,
        onDrag = drag, dragStart = "immediate", width = props.width, height = props.height,
        flex = props.flex, overflowX = props.overflowX, overflowY = props.overflowY,
    }
end

type RangeDrag = { initial: types.PlaybackRange, left: boolean, frames: number, framesPerPixel: number }
local rangeDrags: { [types.Gesture]: RangeDrag } = setmetatable({}, { __mode = "k" })

function timeline.range(track: (types.RangeTrackProps) -> Element, props: types.PlaybackRangeProps): Element
    local frames, range, change = props.frames, props.range, props.onRangeChange
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local start, finish = range.start, range.finish
    assert(start % 1 == 0 and finish % 1 == 0 and start >= 0 and start < finish and finish <= frames,
        "expected a nonempty playback range within the timeline")
    assert(type(change) == "function", "expected an onRangeChange function")
    local function drag(event: types.DragEvent): ()
        local key = event.gesture
        if event.phase == "start" then
            local b = bounds[event.currentTarget]
            if not b or b.width <= 0 or b.height <= 0 then return end
            local x = event.origin.x - b.x
            local a, z = math.abs(x - start / frames * b.width), math.abs(x - finish / frames * b.width)
            if math.min(a, z) > 9 then return end
            rangeDrags[key] = {
                initial = table.clone(range), left = a <= z, frames = frames, framesPerPixel = frames / b.width,
            }
        end
        local state = rangeDrags[key]
        if not state then return end
        local nextRange = table.clone(state.initial)
        if event.phase == "update" or event.phase == "end" then
            local dt = math.round((event.position.x - event.origin.x) * state.framesPerPixel)
            if state.left then
                nextRange.start = math.clamp(nextRange.start + dt, 0, nextRange.finish - 1)
            else
                nextRange.finish = math.clamp(nextRange.finish + dt, nextRange.start + 1, state.frames)
            end
        end
        if event.phase == "end" or event.phase == "cancel" then rangeDrags[key] = nil end
        change({ id = event.id, phase = event.phase, range = nextRange })
    end
    return track {
        id = props.id, width = props.width, height = props.height, flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY,
        start = start / frames, finish = finish / frames,
        dragStart = "immediate", onBounds = measure, onDrag = drag,
    }
end

function timeline.clock(native: Native, props: types.TimecodeProps): Element
    local frames = props.frames
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local function movement(event: types.DragEvent): number
        return (event.position.x - event.origin.x) / frames
    end
    local change = props.onValueChange
    assert(type(change) == "function", "expected an onValueChange function")
    local fraction, onDrag = value.bind({
        id = props.id, value = props.value,
        onValueChange = function(e)
            if e.phase == "update" or e.phase == "end" then e.value = math.round(e.value * frames) / frames end
            change(e)
        end,
    }, movement)
    return native.timeReadout(formatFrame(math.round(fraction * frames), props.frameRate, true), {
        id = props.id, onDrag = onDrag, dragStart = "immediate", width = props.width,
        height = props.height, flex = props.flex, overflowX = props.overflowX, overflowY = props.overflowY,
    })
end

type IconSet = { read [string]: types.Icon }

function timeline.controls(native: Native, icons: { read tabler: IconSet, read lightforest: IconSet }, props: types.PlaybackControlsProps): Element
    local action = props.onAction
    assert(type(action) == "function", "expected an onAction function")
    local buttons = {}
    local function button(name: types.PlaybackAction, icon: types.Icon): ()
        if #buttons > 0 then table.insert(buttons, native.column({}, { width = 4, flex = "none" })) end
        table.insert(buttons, native.transportButton(icon, name == "toggle", {
            id = props.id .. "/" .. name,
            onClick = function() action(name) end,
        }))
    end
    button("first", icons.lightforest.skipBack)
    button("previous", icons.tabler.minus)
    button("toggle", if props.playing then icons.tabler.pause else icons.tabler.play)
    button("next", icons.tabler.plus)
    button("last", icons.lightforest.skipForward)
    return native.row(buttons, { width = props.width, height = props.height or 32, flex = props.flex or "none" })
end

function timeline.readout(native: Native, props: types.InOutReadoutProps): Element
    return native.inOutReadout(
        formatFrame(props.range.start, props.frameRate, false),
        formatFrame(props.range.finish, props.frameRate, false),
        { width = props.width, height = props.height or 32, flex = props.flex or "none" }
    )
end

return table.freeze(timeline)
