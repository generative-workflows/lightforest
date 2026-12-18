local types = require("./internal/types")
local value = require("./internal/value")

local function movement(event: types.DragEvent): number
    local dx = event.position.x - event.origin.x
    local dy = event.position.y - event.origin.y
    return (dx - dy) / 150
end

local function knob(dial: (types.DialProps) -> types.Element, props: types.KnobProps): types.Element
    local fraction, onDrag = value.bind(props, movement)
    return dial {
        id = props.id,
        value = fraction,
        diameter = props.diameter,
        propagation = props.propagation,
        dragStart = "immediate",
        onDrag = onDrag,
    }
end

return knob
