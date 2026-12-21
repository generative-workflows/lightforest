local types = require("./internal/types")
local value = require("./internal/value")

local function movement(event: types.DragEvent): number
    local dx = event.position.x - event.origin.x
    local dy = event.position.y - event.origin.y
    return (dx - dy) / 150
end

local function plain(dial: (types.DialProps) -> types.Element, props: types.KnobProps): types.Element
    local fraction, onDrag = value.bind(props, movement)
    return dial {
        id = props.id,
        width = props.width,
        height = props.height,
        flex = props.flex,
        overflowX = props.overflowX,
        overflowY = props.overflowY,
        value = fraction,
        diameter = props.diameter,
        dragStart = "immediate",
        onDrag = onDrag,
    }
end

local function labeled(
    labeledDial: (types.LabeledDialProps) -> types.Element,
    props: types.LabeledKnobProps
): types.Element
    local fraction, onDrag = value.bind(props, movement)
    return labeledDial {
        id = props.id,
        width = props.width,
        height = props.height,
        flex = props.flex,
        overflowX = props.overflowX,
        overflowY = props.overflowY,
        label = props.label,
        readout = props.readout,
        value = fraction,
        dragStart = "immediate",
        onDrag = onDrag,
    }
end

return table.freeze({ plain = plain, labeled = labeled })
