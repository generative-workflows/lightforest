local ui = require("@lib/ui")
local viewport = require("@lib/ui/internal/viewport")

export type KeyCurveProps = ui.Props & { points: {ui.Point}, color: number }
export type Key = { frame: number, value: number }
export type KeyEvent = {
    id: string, phase: "start" | "update" | "end" | "cancel",
    index: number, key: Key,
}
export type KeyLaneProps = ui.Layout & {
    id: string, frames: number, interval: ui.Interval?, keys: {Key}, color: number,
    onKeyChange: (event: KeyEvent) -> (),
}

local curve = {}
type KeyDrag = {
    index: number, initial: Key, first: number, last: number,
    framesPerPixel: number, height: number,
}
local keyDrags: { [ui.Gesture]: KeyDrag } = setmetatable({}, { __mode = "k" })

-- Keys are in ascending frame order. Keep one neighbor beyond either edge.
local function upperBound(keys: {Key}, frame: number): number
    local lo, hi = 1, #keys + 1
    while lo < hi do
        local mid = math.floor((lo + hi) / 2)
        if keys[mid].frame <= frame then lo = mid + 1 else hi = mid end
    end
    return lo
end

function curve.valueAt(keys: {Key}, frame: number, hold: boolean?): number?
    local index = upperBound(keys, frame)
    if index == 1 then return if keys[1] then keys[1].value else nil end
    local a, b = keys[index - 1], keys[index]
    if hold or not b then return a.value end
    return a.value + (b.value - a.value) * (frame - a.frame) / (b.frame - a.frame)
end

function curve.lane(draw: (KeyCurveProps) -> ui.Element, props: KeyLaneProps): ui.Element
    local keys, frames, view = props.keys, props.frames, viewport.interval(props.interval)
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local start, span = view.start * frames, view.span * frames
    local first = math.max(1, upperBound(keys, start) - 1)
    local last = math.min(#keys, upperBound(keys, start + span))
    local points: {ui.Point} = {}
    for i = first, last do
        local key = keys[i]
        assert(key.frame % 1 == 0 and key.frame >= 0 and key.frame <= frames
            and (i == 1 or key.frame > keys[i - 1].frame), "expected increasing key frames")
        assert(key.value >= 0 and key.value <= 1, "expected a key value in 0–1")
        table.insert(points, { x = (key.frame - start) / span, y = key.value })
    end
    local change = props.onKeyChange
    assert(type(change) == "function", "expected an onKeyChange function")
    local function drag(event: ui.DragEvent): ()
        local gesture = event.gesture
        if event.phase == "start" then
            local b = viewport.bounds(event.currentTarget)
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
    return draw {
        id = props.id, color = props.color, points = points, onBounds = viewport.measure,
        onDrag = drag, dragStart = "immediate", width = props.width, height = props.height,
        flex = props.flex, overflowX = props.overflowX, overflowY = props.overflowY,
    }
end

return table.freeze(curve)
