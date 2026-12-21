local ui = require("@lib/ui")
local value = require("./internal/value")

type DialText = { label: string, readout: string }
export type DialProps = ui.Props & { value: number, diameter: number? }
export type LabeledDialProps = ui.Props & DialText & { value: number }
export type SliderTrackProps = ui.Props & { value: number, readout: string? }
export type KnobProps = value.ValueProps & { diameter: number? }
export type LabeledKnobProps = value.ValueProps & DialText
export type SliderProps = value.ValueProps & { readout: string? }

type Native = {
    dial: (DialProps) -> ui.Element,
    labeledDial: (LabeledDialProps) -> ui.Element,
    sliderTrack: (SliderTrackProps) -> ui.Element,
}

local native: Native = ...
local controls = {}

--[[
    Draws a dial with value clamped to 0–1. The diameter defaults to the theme's
    control height. Supply id and onDrag to implement custom interaction.
]]
function controls.dial(props: DialProps): ui.Element
    return native.dial(props)
end

--[[ Draws a compact dial beside a label and readout. Interactions cover the whole row. ]]
function controls.labeledDial(props: LabeledDialProps): ui.Element
    return native.labeledDial(props)
end

--[[
    Draws a horizontal track with value clamped to 0–1. An optional readout appears
    over the fill. Supply id and onDrag to implement custom interaction.
]]
function controls.sliderTrack(props: SliderTrackProps): ui.Element
    return native.sliderTrack(props)
end

local function dialMovement(event: ui.DragEvent): number
    local dx = event.position.x - event.origin.x
    local dy = event.position.y - event.origin.y
    return (dx - dy) / 150
end

--[[
    Drag up or right to increase the value. The range defaults to 0–1 and
    requires min < max. Shift slows subsequent movement to one tenth speed.
    Ctrl snaps to tenths of the range. Escape restores the starting value.
    Store event.value in onValueChange and call ui.notify() to redraw linked controls.
]]
function controls.knob(props: KnobProps): ui.Element
    local fraction, onDrag = value.bind(props, dialMovement)
    return controls.dial {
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

--[[ Drag the dial, label or readout to adjust the value with the same gestures as controls.knob. ]]
function controls.labeledKnob(props: LabeledKnobProps): ui.Element
    local fraction, onDrag = value.bind(props, dialMovement)
    return controls.labeledDial {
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

local widths: { [ui.Target]: number } = setmetatable({}, { __mode = "k" })

local function onSize(event: ui.SizeEvent): ()
    widths[event.currentTarget] = event.size.width
end

local function trackMovement(event: ui.DragEvent): number
    local width = widths[event.currentTarget]
    if not width or width <= 0 then return 0 end
    return (event.position.x - event.origin.x) / width
end

--[[
    Drag horizontally to adjust a value relative to its starting point. One
    track width spans the range, which defaults to 0–1 and requires min < max.
    Shift slows subsequent movement to one tenth speed. Ctrl snaps to tenths
    of the range. Escape restores the starting value. Store event.value in
    onValueChange and call ui.notify() to refresh the track and its readout.
]]
function controls.slider(props: SliderProps): ui.Element
    local fraction, onDrag = value.bind(props, trackMovement)
    return controls.sliderTrack {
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

return table.freeze(controls)
