local ui = require("@lib/ui")

export type ViewportProps = ui.Layout & {
    id: string,
    interval: ui.Interval?,
    onIntervalChange: ((event: ui.IntervalEvent) -> ())?,
}
export type Seek = {
    value: number,
    onValueChange: (event: ui.ValueEvent) -> (),
}

type Interval = ui.Interval
type Pan = {
    initial: Interval,
    previous: number,
    distance: number,
}
type Seeking = {
    initial: number,
    interval: Interval,
}

local full: Interval = table.freeze({ start = 0, span = 1 })
-- Bounds follow the mount. A different control with the same ID may get
-- no new measurement if its geometry hasn't changed.
local bounds: { [ui.Target]: ui.Bounds } = setmetatable({}, { __mode = "k" })
local pans: { [ui.Gesture]: Pan } = setmetatable({}, { __mode = "k" })
local seeks: { [ui.Gesture]: Seeking } = setmetatable({}, { __mode = "k" })
local active: { [ui.Target]: ui.Gesture } = setmetatable({}, { __mode = "kv" })
local viewport = {}

function viewport.interval(value: Interval?): Interval
    if not value then return full end
    assert(value.span >= 1 / 64 and value.span <= 1 and value.start >= 0 and value.start <= 1 - value.span,
        "expected an interval within 0–1 at 1–64x zoom")
    return value
end

function viewport.bounds(target: ui.Target): ui.Bounds?
    return bounds[target]
end

function viewport.measure(event: ui.BoundsEvent): ()
    bounds[event.currentTarget] = event.bounds
end

local function fraction(frame: ui.Bounds, x: number): number
    return math.clamp((x - frame.x) / frame.width, 0, 1)
end

local function shift(start: number, span: number): Interval
    return { start = math.clamp(start, 0, 1 - span), span = span }
end

function viewport.panWheel(event: ui.WheelEvent, width: number, view: Interval, change: (ui.IntervalEvent) -> ()): ()
    local delta = event.delta
    if math.abs(delta.x) <= math.abs(delta.y) then return end
    local dx = if delta.unit == "lines" then delta.x * 32 else delta.x
    local nextView = shift(view.start - dx / width * view.span, view.span)
    if nextView.start ~= view.start then
        change({ id = event.id, phase = "end", interval = nextView })
    end
end

local function zoom(view: Interval, change: (ui.IntervalEvent) -> (), panX: boolean?): ui.Stopped<(ui.WheelEvent) -> ()>
    local function wheel(event: ui.WheelEvent): ()
        local frame, delta = bounds[event.currentTarget], event.delta
        if not frame or frame.width <= 0 or active[event.currentTarget] then return end
        if math.abs(delta.x) > math.abs(delta.y) then
            if panX then viewport.panWheel(event, frame.width, view, change) end
            return
        end
        if delta.y == 0 then return end
        local dy = if delta.unit == "lines" then delta.y * 32 else delta.y
        local span = math.clamp(view.span / 2 ^ math.clamp(dy / 240, -6, 6), 1 / 64, 1)
        if span == view.span then return end
        local anchor = fraction(frame, event.position.x)
        local nextView = shift(view.start + anchor * (view.span - span), span)
        change({ id = event.id, phase = "end", interval = nextView })
    end
    return ui.stopEvent(wheel)
end

-- Seek and pan share one hit target. The modifier at press time owns the
-- whole gesture, even if the user releases Alt before the mouse button.
function viewport.controls(
    props: ui.Layout & { id: string },
    view: Interval,
    change: ((ui.IntervalEvent) -> ())?,
    playhead: Seek?,
    panX: boolean?
): ui.Props
    local initialValue = if playhead then playhead.value else 0
    local onValueChange = if playhead then playhead.onValueChange else nil
    if playhead then
        assert(math.abs(initialValue) < math.huge, "expected a finite playhead")
        assert(type(onValueChange) == "function", "expected an onValueChange function")
    end
    if change ~= nil then
        assert(type(change) == "function", "expected an onIntervalChange function")
    end
    local function drag(event: ui.DragEvent): ()
        local key, target = event.gesture, event.currentTarget
        local frame = bounds[target]
        if not frame or frame.width <= 0 then return end
        if event.phase == "start" then
            active[target] = key
            if onValueChange and not (change and event.modifiers.alt) then
                seeks[key] = { initial = math.clamp(initialValue, 0, 1), interval = view }
            elseif change then
                pans[key] = { initial = view, previous = 0, distance = 0 }
            end
        end

        local seek, pan = seeks[key], pans[key]
        if event.phase == "end" or event.phase == "cancel" then
            active[target], seeks[key], pans[key] = nil, nil, nil
        end
        if seek and onValueChange then
            local position = fraction(frame, event.position.x)
            local value = if event.phase == "cancel" then seek.initial
                else seek.interval.start + position * seek.interval.span
            onValueChange({ id = event.id, phase = event.phase, value = value })
        elseif pan and change then
            local current = event.position.x - event.origin.x
            pan.distance += (current - pan.previous) * (if event.modifiers.shift then 0.1 else 1)
            pan.previous = current
            local initial = pan.initial
            local start = initial.start - pan.distance / frame.width * initial.span
            change({
                id = event.id, phase = event.phase,
                interval = if event.phase == "cancel" then initial else shift(start, initial.span),
            })
        end
    end

    return {
        id = props.id, width = props.width, height = props.height, flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY,
        onBounds = if change or playhead then viewport.measure else nil,
        onWheel = if change then zoom(view, change, panX) else nil,
        dragStart = "immediate",
        onDrag = if change or playhead then drag else nil,
    }
end

return table.freeze(viewport)
