local types = require("./internal/types")
local value = require("./internal/value")

local widths: { [types.Target]: number } = setmetatable({}, { __mode = "k" })

local function onSize(event: types.SizeEvent): ()
    widths[event.currentTarget] = event.size.width
end

local function movement(event: types.DragEvent): number
    local width = widths[event.currentTarget]
    if not width or width <= 0 then return 0 end
    return (event.position.x - event.origin.x) / width
end

local function slider(track: (types.SliderTrackProps) -> types.Element, props: types.SliderProps): types.Element
    local fraction, onDrag = value.bind(props, movement)
    return track {
        id = props.id,
        width = props.width,
        height = props.height,
        flex = props.flex,
        overflowX = props.overflowX,
        overflowY = props.overflowY,
        value = fraction,
        readout = props.readout,
        dragStart = "immediate",
        onSize = onSize,
        onDrag = onDrag,
    }
end

return slider
