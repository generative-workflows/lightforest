local types = require("./internal/types")

type Interval = types.Interval
type Pan = {
    initial: Interval,
    previous: number,
    distance: number,
}
type Seek = {
    initial: number,
    interval: Interval,
}

local full: Interval = table.freeze({ start = 0, span = 1 })
local bounds: { [types.Target]: types.Bounds } = setmetatable({}, { __mode = "k" })
local pans: { [types.Gesture]: Pan } = setmetatable({}, { __mode = "k" })
local seeks: { [types.Gesture]: Seek } = setmetatable({}, { __mode = "k" })
local active: { [types.Target]: types.Gesture } = setmetatable({}, { __mode = "kv" })
local signal = {}

function signal.interval(value: Interval?): Interval
    if not value then return full end
    assert(value.span >= 1 / 64 and value.span <= 1 and value.start >= 0 and value.start <= 1 - value.span,
        "expected an interval within 0–1 at 1–64x zoom")
    return value
end

export type Samples = {
    values: {number},
    first: number,
    total: number,
    start: number,
    span: number,
}

-- Keep the original coordinates so that a partially visible bin stays clipped.
-- A trace has one fewer interval than samples and needs both endpoint samples.
function signal.samples(values: {number}, view: Interval, trace: boolean): Samples
    local total = #values
    local first = 0
    if view.span < 1 and total > 0 then
        local count = if trace then total - 1 else total
        first = math.floor(view.start * count)
        local last = math.ceil((view.start + view.span) * count) + (if trace then 1 else 0)
        values = table.move(values, first + 1, math.min(last, total), 1, {})
    end
    return { values = values, first = first, total = total, start = view.start, span = view.span }
end

local function measure(event: types.BoundsEvent): ()
    bounds[event.currentTarget] = event.bounds
end

local function fraction(frame: types.Bounds, x: number): number
    return math.clamp((x - frame.x) / frame.width, 0, 1)
end

local function shift(start: number, span: number): Interval
    return { start = math.clamp(start, 0, 1 - span), span = span }
end

function signal.panWheel(event: types.WheelEvent, width: number, view: Interval, change: (types.IntervalEvent) -> ()): ()
    local delta = event.delta
    if math.abs(delta.x) <= math.abs(delta.y) then return end
    local dx = if delta.unit == "lines" then delta.x * 32 else delta.x
    local nextView = shift(view.start - dx / width * view.span, view.span)
    if nextView.start ~= view.start then
        change({ id = event.id, phase = "end", interval = nextView })
    end
end

local function zoom(view: Interval, change: (types.IntervalEvent) -> (), panX: boolean?): types.Stopped<(types.WheelEvent) -> ()>
    local function wheel(event: types.WheelEvent): ()
        local frame, delta = bounds[event.currentTarget], event.delta
        if not frame or frame.width <= 0 or active[event.currentTarget] then return end
        if math.abs(delta.x) > math.abs(delta.y) then
            if panX then signal.panWheel(event, frame.width, view, change) end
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
    return { handler = wheel, propagation = "stop" }
end

-- Seek and pan share one hit target. The modifier at press time owns the
-- whole gesture, even if the user releases Alt before the mouse button.
function signal.controls(
    props: types.Layout & { id: string },
    view: Interval,
    change: ((types.IntervalEvent) -> ())?,
    playhead: types.PlayheadProps?,
    panX: boolean?
): types.Props
    local initialValue = if playhead then playhead.value else 0
    local onValueChange = if playhead then playhead.onValueChange else nil
    if playhead then
        assert(math.abs(initialValue) < math.huge, "expected a finite playhead")
        assert(type(onValueChange) == "function", "expected an onValueChange function")
    end
    if change ~= nil then
        assert(type(change) == "function", "expected an onIntervalChange function")
    end
    local function drag(event: types.DragEvent): ()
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
        onBounds = if change or playhead then measure else nil,
        onWheel = if change then zoom(view, change, panX) else nil,
        dragStart = "immediate",
        onDrag = if change or playhead then drag else nil,
    }
end

return table.freeze(signal)
