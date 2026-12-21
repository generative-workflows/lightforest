local ui = require("@lib/ui")

export type ValueProps = ui.Layout & {
    id: string,
    value: number,
    min: number?,
    max: number?,
    onValueChange: (event: ui.ValueEvent) -> (),
}

type Drag = {
    initial: number,
    min: number,
    span: number,
    previous: number,
    travel: number,
}

-- The VM releases the key even when a removed target gets no final event.
local gestures: { [ui.Gesture]: Drag } = setmetatable({}, { __mode = "k" })
local value = {}

--[[
    Returns the current normalized value and a listener. The movement function
    projects total pointer displacement onto the control's range.
]]
function value.bind(
    props: ValueProps,
    movement: (ui.DragEvent) -> number
): (number, (ui.DragEvent) -> ())
    local min = props.min or 0
    local max = props.max or 1
    local span = max - min
    assert(span > 0 and span < math.huge, "expected a finite increasing range")
    assert(math.abs(props.value) < math.huge, "expected a finite value")
    assert(type(props.onValueChange) == "function", "expected an onValueChange function")
    local initial = math.clamp(props.value, min, max)
    local onValueChange = props.onValueChange

    local function onDrag(event: ui.DragEvent): ()
        local key = event.gesture
        if event.phase == "start" then
            gestures[key] = { initial = initial, min = min, span = span, previous = 0, travel = 0 }
        end

        local drag = gestures[key]
        if not drag then return end

        local result = drag.initial
        if event.phase == "update" or event.phase == "end" then
            -- Scale only new movement. Snapping and clamping never feed back into travel.
            local current = movement(event)
            local scale = if event.modifiers.shift then 0.1 else 1
            drag.travel += (current - drag.previous) * scale
            drag.previous = current
            local fraction = (drag.initial - drag.min) / drag.span + drag.travel
            if event.modifiers.control then
                fraction = math.round(fraction * 10) / 10
            end
            result = drag.min + math.clamp(fraction, 0, 1) * drag.span
        end

        if event.phase == "end" or event.phase == "cancel" then
            gestures[key] = nil
        end
        onValueChange({ id = event.id, phase = event.phase, value = result })
    end

    return (initial - min) / span, onDrag
end

return table.freeze(value)
