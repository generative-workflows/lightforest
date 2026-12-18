local types = require("./ui/internal/types")
local knob = require("./ui/knob")
local slider = require("./ui/slider")

export type Element = types.Element
export type View = { build: () -> Element }

--[[
    An opaque key for one drag. Every event in the drag shares this key across
    rebuilds. Use it in a weak-keyed table to keep temporary state. Removing
    the target or its listener ends delivery silently and releases the VM's key.
]]
export type Gesture = types.Gesture

--[[
    A raw drag sample. The element ID identifies the target, and gesture
    identifies this drag. Positions are window pixels. Origin and bounds stay
    fixed at press time. Subtract origin from position on each axis to get
    total movement. Modifiers describe the keys held for this sample.
]]
export type DragEvent = types.DragEvent

--[[
    Listeners require an ID unique in the view. Queued events use the latest
    listener for the same mount. Removing an element ends its mount.
    Clicks bubble by default. Set dragStart to "immediate" to begin on press
    instead of waiting for more than two pixels of movement.
]]
export type Interactions = types.Interactions

--[[ A normalized value, an optional diameter in pixels, and optional interactions. ]]
export type DialProps = types.DialProps

--[[ A normalized value, optional readout text, and optional interactions. ]]
export type SliderTrackProps = types.SliderTrackProps

--[[
    A knob or slider proposal with the control ID, phase, and value in the
    supplied range. The "start" and "cancel" phases carry the starting value.
    Use "update" for live feedback and "end" to commit a change.
]]
export type ValueEvent = types.ValueEvent

--[[ Supply id, value, and onChange. Optional fields include min, max, and diameter. ]]
export type KnobProps = types.KnobProps

--[[ Supply id, value, and onChange. Optional fields include min, max, and text. ]]
export type SliderProps = types.SliderProps
export type ButtonProps = Interactions & { text: string }
type Grid = { columns: number, children: {Element} }
export type GridProps = (Grid & Interactions) | (Grid & { read onClick: nil, read onDrag: nil })

type Native = {
    column: ({Element}, Interactions?) -> Element,
    grid: (GridProps) -> Element,
    text: (string, Interactions?) -> Element,
    button: (ButtonProps) -> Element,
    dial: (DialProps) -> Element,
    sliderTrack: (SliderTrackProps) -> Element,
    notify: () -> (),
}

local native: Native = ...
local ui = {}

--[[ Creates text for the current build. ]]
function ui.text(text: string, interactions: Interactions?): Element
    return native.text(text, interactions)
end

--[[ Creates a keyed button. A shared click handler receives the button ID. ]]
function ui.button(props: ButtonProps): Element
    return native.button(props)
end

--[[
    Draws a dial with value clamped to 0–1. The diameter defaults to the theme's
    control height. Supply id and onDrag to implement custom interaction.
]]
function ui.dial(props: DialProps): Element
    return native.dial(props)
end

--[[
    Draws a horizontal track with value clamped to 0–1. Optional text appears
    over the fill. Supply id and onDrag to implement custom interaction.
]]
function ui.sliderTrack(props: SliderTrackProps): Element
    return native.sliderTrack(props)
end

--[[
    Drag up or right to increase the value. The range defaults to 0–1 and
    requires min < max. Shift slows subsequent movement to one tenth speed.
    Ctrl snaps to tenths of the range. Escape restores the starting value.
    Store event.value in onChange and call ui.notify() to redraw linked controls.
]]
function ui.knob(props: KnobProps): Element
    return knob(ui.dial, props)
end

--[[
    Drag horizontally to adjust a value relative to its starting point. One
    track width spans the range, which defaults to 0–1 and requires min < max.
    Shift slows subsequent movement to one tenth speed. Ctrl snaps to tenths
    of the range. Escape restores the starting value. Store event.value in
    onChange and call ui.notify() to refresh the track and its text.
]]
function ui.slider(props: SliderProps): Element
    return slider(ui.sliderTrack, props)
end

--[[ Stacks the supplied elements vertically in order. ]]
function ui.column(children: {Element}, interactions: Interactions?): Element
    return native.column(children, interactions)
end

--[[ Arranges the children in rows with a fixed number of columns. ]]
function ui.grid(props: GridProps): Element
    return native.grid(props)
end

--[[ Requests one rebuild when the current view callback returns. ]]
function ui.notify(): ()
    native.notify()
end

return table.freeze(ui)
