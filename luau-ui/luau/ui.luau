local types = require("./ui/internal/types")
local knob = require("./ui/knob")
local slider = require("./ui/slider")

export type Element = types.Element
export type View = { build: () -> Element }

--[[ An opaque value from an icon set, such as icons.tabler.play. ]]
export type Icon = types.Icon

--[[
    An opaque key for one drag. Every event in the drag shares this key across
    rebuilds. Use it in a weak-keyed table to keep temporary state. Removing
    the target or its listener ends delivery silently and releases the VM's key.
]]
export type Gesture = types.Gesture

export type Point = types.Point
export type Bounds = types.Bounds
export type Modifiers = types.Modifiers

--[[
    A raw drag sample. The element ID identifies the target, and gesture
    identifies this drag. Positions are window pixels. Origin and bounds stay
    fixed at press time. Subtract origin from position on each axis to get
    total movement. Modifiers describe the keys held for this sample.
]]
export type DragEvent = types.DragEvent

export type ScrollDelta = types.ScrollDelta
export type TouchPhase = types.TouchPhase
export type ScrollSource = types.ScrollSource

--[[
    Position and target bounds are in window pixels. Delta keeps both axes
    and the original units. Wheels and trackpads use the "pointer" source.
    A wheel may send only "moved" samples.
]]
export type ScrollEvent = types.ScrollEvent

--[[
    Listeners require an ID unique in the view. Queued events use the latest
    listener for the same mount. Removing an element ends its mount.
    Clicks and scrolls bubble by default. The innermost draggable element
    owns the drag. Set dragStart to "immediate" to begin on press instead
    of waiting for more than two pixels of movement.
]]
export type Interactions = types.Interactions

export type ProgressProps = types.ProgressProps
export type LevelMeterProps = types.LevelMeterProps
export type MediaPlaceholderProps = types.MediaPlaceholderProps

--[[ A normalized value, an optional diameter in pixels, and optional interactions. ]]
export type DialProps = types.DialProps

--[[ A compact dial with a label and formatted readout. ]]
export type LabeledDialProps = types.LabeledDialProps

--[[ A normalized value, an optional readout, and optional interactions. ]]
export type SliderTrackProps = types.SliderTrackProps

--[[
    A knob or slider proposal with the control ID, phase, and value in the
    supplied range. The "start" and "cancel" phases carry the starting value.
    Use "update" for live feedback and "end" to commit a change.
]]
export type ValueEvent = types.ValueEvent

--[[ Supply id, value, and onChange. Optional fields include min, max, and diameter. ]]
export type KnobProps = types.KnobProps

--[[ Supply a label and a formatted readout alongside the knob's numeric value. ]]
export type LabeledKnobProps = types.LabeledKnobProps

--[[ Supply id, value, and onChange. Optional fields include min, max, and readout. ]]
export type SliderProps = types.SliderProps
export type ButtonProps = Interactions & { text: string }
export type GridProps = types.GridProps

type Native = {
    column: ({Element}, Interactions?) -> Element,
    grid: (GridProps) -> Element,
    text: (string, Interactions?) -> Element,
    title: (string, Interactions?) -> Element,
    label: (string, Interactions?) -> Element,
    caption: (string, Interactions?) -> Element,
    navigationMessage: (string, Interactions?) -> Element,
    navigationStatus: (string, Interactions?) -> Element,
    sigil: (number, Interactions?) -> Element,
    icon: (Icon, number?) -> Element,
    elapsedTime: (number, Interactions?) -> Element,
    mediaPlaceholder: (MediaPlaceholderProps) -> Element,
    rule: (Interactions?) -> Element,
    progress: (ProgressProps) -> Element,
    levelMeter: (LevelMeterProps) -> Element,
    sparkbars: ({number}, Interactions?) -> Element,
    sparkline: ({number}, Interactions?) -> Element,
    button: (ButtonProps) -> Element,
    dial: (DialProps) -> Element,
    labeledDial: (LabeledDialProps) -> Element,
    sliderTrack: (SliderTrackProps) -> Element,
    notify: () -> (),
}

local native: Native = ...
local ui = {}

--[[
    Wrap an onClick or onScroll handler to stop that event from bubbling
    to ancestors. Stopping a click still allows a parent drag to start.
]]
function ui.stopEvent<T>(handler: (T) -> ()): types.Stopped<(T) -> ()>
    return { handler = handler, propagation = "stop" }
end

--[[ Creates text for the current build. ]]
function ui.text(text: string, interactions: Interactions?): Element
    return native.text(text, interactions)
end

--[[ Creates a single-line title that truncates to fit. ]]
function ui.title(text: string, interactions: Interactions?): Element
    return native.title(text, interactions)
end

--[[ Names a control or displays its value on one line. ]]
function ui.label(text: string, interactions: Interactions?): Element
    return native.label(text, interactions)
end

--[[ Shows secondary details in muted monospace text. ]]
function ui.caption(text: string, interactions: Interactions?): Element
    return native.caption(text, interactions)
end

--[[ Shows a single empty or loading row in a navigation list. ]]
function ui.navigationMessage(text: string, interactions: Interactions?): Element
    return native.navigationMessage(text, interactions)
end

--[[ Shows a monospaced status line below a navigation list. ]]
function ui.navigationStatus(text: string, interactions: Interactions?): Element
    return native.navigationStatus(text, interactions)
end

--[[ Draws the Lightforest mark at the requested visible size in pixels. ]]
function ui.sigil(size: number, interactions: Interactions?): Element
    return native.sigil(size, interactions)
end

--[[ Draws an icon from @extension/icons. Size defaults to half the theme's control height. ]]
function ui.icon(glyph: Icon, size: number?): Element
    return native.icon(glyph, size)
end

--[[ Shows elapsed whole minutes and seconds, such as 1:05. ]]
function ui.elapsedTime(seconds: number, interactions: Interactions?): Element
    return native.elapsedTime(seconds, interactions)
end

--[[ Fills the available canvas with an empty, loading or error message and its icon. ]]
function ui.mediaPlaceholder(props: MediaPlaceholderProps): Element
    return native.mediaPlaceholder(props)
end

--[[ Draws a one-pixel divider across the available width. ]]
function ui.rule(interactions: Interactions?): Element
    return native.rule(interactions)
end

--[[ Draws a thin progress bar with value clamped to 0–1. ]]
function ui.progress(props: ProgressProps): Element
    return native.progress(props)
end

--[[ Shows a segmented level and readout. Both value and optional peak clamp to 0–1. ]]
function ui.levelMeter(props: LevelMeterProps): Element
    return native.levelMeter(props)
end

--[[ Fills the available area with normalized bars. Each pixel column keeps its highest sample. ]]
function ui.sparkbars(values: {number}, interactions: Interactions?): Element
    return native.sparkbars(values, interactions)
end

--[[ Draws a normalized trace in the available area. Non-finite samples leave gaps. ]]
function ui.sparkline(values: {number}, interactions: Interactions?): Element
    return native.sparkline(values, interactions)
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

--[[ Draws a compact dial beside a label and readout. Interactions cover the whole row. ]]
function ui.labeledDial(props: LabeledDialProps): Element
    return native.labeledDial(props)
end

--[[
    Draws a horizontal track with value clamped to 0–1. An optional readout appears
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
    return knob.plain(ui.dial, props)
end

--[[ Drag the dial, label or readout to adjust the value with the same gestures as ui.knob. ]]
function ui.labeledKnob(props: LabeledKnobProps): Element
    return knob.labeled(ui.labeledDial, props)
end

--[[
    Drag horizontally to adjust a value relative to its starting point. One
    track width spans the range, which defaults to 0–1 and requires min < max.
    Shift slows subsequent movement to one tenth speed. Ctrl snaps to tenths
    of the range. Escape restores the starting value. Store event.value in
    onChange and call ui.notify() to refresh the track and its readout.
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
