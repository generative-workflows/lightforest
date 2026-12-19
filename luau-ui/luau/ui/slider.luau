local types = require("./internal/types")
local value = require("./internal/value")

local function movement(event: types.DragEvent): number
    local dx = event.position.x - event.origin.x
    return dx / math.max(event.bounds.width, 1)
end

local function slider(track: (types.SliderTrackProps) -> types.Element, props: types.SliderProps): types.Element
    local fraction, onDrag = value.bind(props, movement)
    return track {
        id = props.id,
        width = props.width,
        height = props.height,
        flex = props.flex,
        value = fraction,
        readout = props.readout,
        dragStart = "immediate",
        onDrag = onDrag,
    }
end

return slider
