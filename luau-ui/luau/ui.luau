local types = require("./ui/internal/types")
local knob = require("./ui/knob")
local slider = require("./ui/slider")
local scrolling = require("./ui/scrollbar")
local signal = require("./ui/signal")

export type Element = types.Element
export type View = { build: () -> Element }

--[[ An opaque value from an icon set, such as icons.tabler.play. ]]
export type Icon = types.Icon

--[[
    An opaque key shared by events from one mounted element. It survives
    rebuilds while the ID remains in the view. Removing the element releases
    the key, so a weak-keyed table can keep state for the element's lifetime.
]]
export type Target = types.Target

--[[
    An opaque key for one drag. Every event in the drag shares this key across
    rebuilds. Use it in a weak-keyed table to keep temporary state. Removing
    the target or its listener ends delivery silently and releases the VM's key.
]]
export type Gesture = types.Gesture

export type Point = types.Point
export type Size = types.Size
export type Bounds = types.Bounds
export type SizeEvent = types.SizeEvent
export type BoundsEvent = types.BoundsEvent
export type Modifiers = types.Modifiers

--[[
    A raw drag sample. The gesture key identifies this drag across rebuilds.
    Positions are in window pixels. Subtract the initial press (origin)
    from position on each axis to get total movement. Modifiers describe
    the keys held for this sample.
]]
export type DragEvent = types.DragEvent

export type WheelDelta = types.WheelDelta
export type TouchPhase = types.TouchPhase
export type WheelSource = types.WheelSource

--[[
    onWheel reports input even if the content stays still. Position is in
    window pixels. Delta keeps both axes and the original units. Wheels and
    trackpads use the "pointer" source. A wheel may send only "moved" samples.
]]
export type WheelEvent = types.WheelEvent

--[[
    Listeners, scroll handles and native scrolling require an ID unique in
    the view. Queued events use the latest listener for the same mount.
    Removing an element ends its mount.
    The id and currentTarget identify the element whose listener is running.
    Clicks and wheel events bubble by default. The innermost draggable element
    owns the drag. Set dragStart to "immediate" to begin on press instead
    of waiting for more than two pixels of movement.

    Choose onSize for dimensions or onBounds to include window position.
    These events report the first observed value and subsequent changes in
    pixels. They do not bubble. Replacing the callback continues observation.
    Removing and reattaching the listener requests a fresh initial reading.
]]
export type Interactions = types.Interactions

--[[ Dimensions are in pixels. "full" uses the parent's entire dimension. ]]
export type Length = types.Length

--[[
    In a row or column, a positive weight shares the remaining space with
    other flexible children. "auto" grows or shrinks from the natural size.
    "none" keeps the requested size.
]]
export type Flex = types.Flex

--[[
    Omitted axes keep the element's style, normally "visible". "clip" masks
    overflow while preserving the natural minimum size. "hidden" also allows
    shrinking. "scroll" enables native scrolling without drawing a scrollbar.
    Give the container a bounded size and use flex = "none" on children that
    should keep their size.
]]
export type Overflow = types.Overflow
export type Layout = types.Layout
export type Insets = types.Insets
export type Positioned = types.Positioned
export type Columns = types.Columns
type Layers = { read [number]: Element | Positioned }
export type Props = types.Props
export type ScrollHandle = types.ScrollHandle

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

--[[ Supply id, value, and onValueChange. Optional fields include min, max, and diameter. ]]
export type KnobProps = types.KnobProps

--[[ Supply a label and a formatted readout alongside the knob's numeric value. ]]
export type LabeledKnobProps = types.LabeledKnobProps

--[[ Supply id, value, and onValueChange. Optional fields include min, max, and readout. ]]
export type SliderProps = types.SliderProps
export type ButtonProps = Interactions & { text: string }
export type GridProps = types.GridProps

export type NavigationItemProps = types.NavigationItemProps
export type NavigationSectionProps = types.NavigationSectionProps
export type DisclosureProps = types.DisclosureProps
export type Tab = types.Tab
export type TabsProps = types.TabsProps
export type ScrollbarProps = types.ScrollbarProps
export type NavigationFooterProps = types.NavigationFooterProps
export type Interval = types.Interval
export type IntervalEvent = types.IntervalEvent
export type ScopeProps = types.ScopeProps
export type Channel = types.Channel
export type SpectrumProps = types.SpectrumProps
export type PlayheadProps = types.PlayheadProps
export type WaveformProps = types.WaveformProps

type SpectrumLayer = { samples: signal.Samples, color: number }
type Header = (string, boolean, Props) -> Element

type Native = {
    row: ({Element}, Props?) -> Element,
    column: ({Element}, Props?) -> Element,
    scrollHandle: () -> ScrollHandle,
    stack: (Layers, Props?) -> Element,
    grid: (GridProps) -> Element,
    text: (string, Props?) -> Element,
    title: (string, Props?) -> Element,
    label: (string, Props?) -> Element,
    axisLabel: (string) -> Element,
    caption: (string, Props?) -> Element,
    navigationHeading: (string) -> Element,
    navigationItem: Header,
    branchHeader: Header,
    groupHeader: Header,
    controlTab: Header,
    choiceTab: Header,
    controlStrip: () -> Element,
    footerGrip: (Props) -> Element,
    footerPanel: ({Element}, Props?) -> Element,
    scrollThumb: (types.Axis, boolean, Props) -> Element,
    scopeTrace: (signal.Samples, Props) -> Element,
    spectrumBars: ({SpectrumLayer}, Props) -> Element,
    waveformBars: (signal.Samples, number, Props) -> Element,
    seekTrack: (ProgressProps) -> Element,
    navigationMessage: (string, Props?) -> Element,
    navigationStatus: (string, Props?) -> Element,
    sigil: (number, Props?) -> Element,
    icon: (Icon, number?, Layout?) -> Element,
    elapsedTime: (number, Props?) -> Element,
    mediaPlaceholder: (MediaPlaceholderProps) -> Element,
    rule: (Props?) -> Element,
    progress: (ProgressProps) -> Element,
    levelMeter: (LevelMeterProps) -> Element,
    sparkbars: ({number}, Props?) -> Element,
    sparkline: ({number}, Props?) -> Element,
    button: (ButtonProps) -> Element,
    dial: (DialProps) -> Element,
    labeledDial: (LabeledDialProps) -> Element,
    sliderTrack: (SliderTrackProps) -> Element,
    notify: () -> (),
}

local native: Native = ...
local ui = {}

--[[
    Wrap an onClick or onWheel handler to stop that event from bubbling
    to ancestors. Stopping a click still allows a parent drag to start.
    Stopping a wheel event still allows this element to scroll.
]]
function ui.stopEvent<A...>(handler: (A...) -> ()): types.Stopped<(A...) -> ()>
    return { handler = handler, propagation = "stop" }
end

--[[ Creates text for the current build. ]]
function ui.text(text: string, props: Props?): Element
    return native.text(text, props)
end

--[[ Creates a single-line title that truncates to fit. ]]
function ui.title(text: string, props: Props?): Element
    return native.title(text, props)
end

--[[ Names a control or displays its value on one line. ]]
function ui.label(text: string, props: Props?): Element
    return native.label(text, props)
end

--[[ Shows secondary details in muted monospace text. ]]
function ui.caption(text: string, props: Props?): Element
    return native.caption(text, props)
end

--[[ Shows a single empty or loading row in a navigation list. ]]
function ui.navigationMessage(text: string, props: Props?): Element
    return native.navigationMessage(text, props)
end

--[[ Shows a monospaced status line below a navigation list. ]]
function ui.navigationStatus(text: string, props: Props?): Element
    return native.navigationStatus(text, props)
end

--[[ Draws the Lightforest mark at the requested visible size in pixels. ]]
function ui.sigil(size: number, props: Props?): Element
    return native.sigil(size, props)
end

--[[ Draws an icon from @extension/icons. Size defaults to half the theme's control height. ]]
function ui.icon(glyph: Icon, size: number?, layout: Layout?): Element
    return native.icon(glyph, size, layout)
end

--[[ Shows elapsed whole minutes and seconds, such as 1:05. ]]
function ui.elapsedTime(seconds: number, props: Props?): Element
    return native.elapsedTime(seconds, props)
end

--[[ Fills the available canvas with an empty, loading or error message and its icon. ]]
function ui.mediaPlaceholder(props: MediaPlaceholderProps): Element
    return native.mediaPlaceholder(props)
end

--[[ Draws a one-pixel divider across the available width. ]]
function ui.rule(props: Props?): Element
    return native.rule(props)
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
function ui.sparkbars(values: {number}, props: Props?): Element
    return native.sparkbars(values, props)
end

--[[ Draws a normalized trace in the available area. Non-finite samples leave gaps. ]]
function ui.sparkline(values: {number}, props: Props?): Element
    return native.sparkline(values, props)
end

--[[ Creates a keyed button. Its click handler receives (id, currentTarget). ]]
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
    Store event.value in onValueChange and call ui.notify() to redraw linked controls.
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
    onValueChange and call ui.notify() to refresh the track and its readout.
]]
function ui.slider(props: SliderProps): Element
    return slider(ui.sliderTrack, props)
end

--[[ Arranges children horizontally, centered vertically. ]]
function ui.row(children: {Element}, props: Props?): Element
    return native.row(children, props)
end

--[[ Stacks the supplied elements vertically in order. ]]
function ui.column(children: {Element}, props: Props?): Element
    return native.column(children, props)
end

--[[
    Keep one handle per element across builds and pass it as scrollHandle.
    Call scrollTo with { x, y } in pixels from the top left, or scrollToBottom
    to reach the bottom after layout. Call ui.notify() to rebuild. The latest
    request applies once. Use "hidden" for movement without native wheel input.
]]
function ui.scrollHandle(): ScrollHandle
    return native.scrollHandle()
end

--[[
    Position a child inside a stack using pixel offsets from its edges.
    Opposing offsets stretch the child to fill the space between them.
]]
function ui.positioned(child: Element, insets: Insets): Positioned
    return { child = child, insets = insets }
end

--[[ Layers children in order, with later children painted on top. ]]
function ui.stack(children: Layers, props: Props?): Element
    return native.stack(children, props)
end

--[[ Fit as many equal columns as the grid's width permits, down to one. ]]
function ui.autoFit(minWidth: number): Columns
    return { minWidth = minWidth }
end

--[[ Arrange children in a fixed column count or use ui.autoFit in a bounded grid. ]]
function ui.grid(props: GridProps): Element
    return native.grid(props)
end

--[[ Requests one rebuild when the current view callback returns. ]]
function ui.notify(): ()
    native.notify()
end

--[[ Shows a selectable navigation row. Keep selected in the view and update it from onClick. ]]
function ui.navigationItem(props: NavigationItemProps): Element
    return native.navigationItem(props.text, props.selected, props)
end

--[[ Groups rows beneath a muted heading. Place sections inside a bounded scrolling column. ]]
function ui.navigationSection(props: NavigationSectionProps): Element
    return ui.column({
        native.navigationHeading(props.title),
        ui.column(props.children, { flex = "none" }),
    }, { width = props.width or "full", height = props.height, flex = props.flex or "none" })
end

local function disclosure(header: Header, indent: number, props: DisclosureProps): Element
    local expanded, toggle = props.expanded, props.onToggle
    assert(type(toggle) == "function", "expected an onToggle function")
    local head = header(props.title, expanded, {
        id = props.id,
        flex = 1,
        onClick = function() toggle(not expanded) end,
    })
    local line = { head }
    if props.actions then table.insert(line, props.actions) end
    local rows = { ui.row(line, { flex = "none" }) }
    if expanded then
        local children = props.children()
        if indent > 0 then
            local space = ui.column({}, { width = indent, flex = "none" })
            table.insert(rows, ui.row({ space, ui.column(children, { flex = 1 }) }, { flex = "none" }))
        else
            table.move(children, 1, #children, #rows + 1, rows)
        end
    end
    return ui.column(rows, { width = props.width or "full", height = props.height, flex = props.flex or "none" })
end

--[[ Builds indented children only when expanded. Trailing actions stay outside the toggle target. ]]
function ui.chevronBranch(props: DisclosureProps): Element
    return disclosure(native.branchHeader, 16, props)
end

--[[ Groups controls under a disclosure button. Keep their values in the view while collapsed. ]]
function ui.controlGroup(props: DisclosureProps): Element
    return disclosure(native.groupHeader, 0, props)
end

local function tabs(tab: Header, props: TabsProps, gap: number): Element
    local items = {}
    local select = props.onSelect
    assert(type(select) == "function", "expected an onSelect function")
    for _, item in props.items do
        if gap > 0 and #items > 0 then table.insert(items, ui.column({}, { width = gap, flex = "none" })) end
        local key = item.id
        table.insert(items, tab(item.text, key == props.selected, {
            id = props.id .. "/tab/" .. key, height = "full",
            flex = if props.scrollHandle then "none" else nil,
            onClick = function() select(key) end,
        }))
    end
    local row = { ui.row(items, {
        id = props.id, scrollHandle = props.scrollHandle,
        height = "full", flex = 1, overflowX = "scroll", overflowY = "hidden",
    }) }
    if props.actions then table.insert(row, props.actions) end
    return ui.row(row, { width = "full", height = "full" })
end

--[[ Scroll compact outlined settings tabs horizontally. Optional trailing actions stay fixed. ]]
function ui.controlTabs(props: TabsProps): Element
    return ui.stack({
        native.controlStrip(),
        ui.positioned(tabs(native.controlTab, props, 0), { left = 0, top = 0, right = 0, bottom = 0 }),
    }, { width = props.width or "full", height = props.height or 28, flex = props.flex or "none" })
end

--[[ Underline the selected choice. Supply a scrollHandle to scroll instead of shrinking tabs. ]]
function ui.choiceTabs(props: TabsProps): Element
    return ui.column({ tabs(native.choiceTab, props, 1) }, {
        width = props.width or "full", height = props.height or 28, flex = props.flex or "none",
    })
end

--[[
    Scroll children vertically or horizontally with a draggable thumb. Keep a separate
    ui.scrollHandle() per scrollbar across builds. The default axis is vertical.
]]
function ui.scrollbar(props: ScrollbarProps): Element
    return scrolling.bar(native, props)
end

--[[
    Scroll a list above a resizable preview. Store event.value as footerHeight in pixels.
    The preview occupies at most 70% of the panel. Escape restores the requested height.
]]
function ui.navigationFooter(props: NavigationFooterProps): Element
    return scrolling.footer(native, props)
end

--[[ Draws a seek line and tick at a normalized position. ]]
function ui.seekTrack(props: ProgressProps): Element
    return native.seekTrack(props)
end

--[[
    Press or drag to seek to an absolute fraction in 0–1. Escape restores the position
    before the press. Apply event.value and call ui.notify() to update the track.
]]
function ui.mediaPlayhead(props: PlayheadProps): Element
    local listeners = signal.controls(props, signal.interval(nil), nil, props)
    return ui.seekTrack({
        id = props.id, value = props.value, width = props.width, height = props.height, flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY,
        onBounds = listeners.onBounds, onDrag = listeners.onDrag, dragStart = "immediate",
    })
end

--[[
    Draw a signed trace from samples in -1–1. To enable pointer-centered wheel zoom
    and horizontal drag panning, store event.interval in onIntervalChange, pass it back
    as interval, and call ui.notify(). The interval starts at { start = 0, span = 1 }.
    Enabling zoom consumes wheel events, including at the 1x and 64x limits.
]]
function ui.scope(props: ScopeProps): Element
    local view = signal.interval(props.interval)
    return native.scopeTrace(signal.samples(props.samples, view, true), signal.controls(props, view, props.onIntervalChange, nil))
end

--[[
    Overlay channels in order, each with normalized values and a 24-bit RGB color.
    Uses the same interval as ui.scope. Supply formatFrequency to label the visible
    range using fractions of the full frequency domain.
]]
function ui.spectrum(props: SpectrumProps): Element
    local view = signal.interval(props.interval)
    local channels: {SpectrumLayer} = {}
    for _, channel in props.channels do
        table.insert(channels, { samples = signal.samples(channel.values, view, false), color = channel.color })
    end
    local format = props.formatFrequency
    local plot: Layout & { id: string } = if format then { id = props.id, flex = 1, height = "full" } else props
    local bars = native.spectrumBars(channels, signal.controls(plot, view, props.onIntervalChange, nil))
    if not format then return bars end

    local function spacer(): Element
        return ui.column({}, { flex = 1 })
    end
    local axis = ui.column({
        native.axisLabel("1.0"), spacer(), native.axisLabel("0.5"), spacer(), native.axisLabel("0.0"),
    }, { width = 44.8, height = "full", flex = "none" })
    return ui.column({
        ui.row({ axis, bars }, { flex = 1 }),
        ui.row({
            ui.column({}, { width = 44.8, flex = "none" }),
            native.axisLabel(format(view.start)), spacer(),
            native.axisLabel(format(view.start + view.span / 2)), spacer(),
            native.axisLabel(format(view.start + view.span)),
        }, { flex = "none" }),
    }, {
        width = props.width or "full", height = props.height or "full", flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY, id = props.id .. "/axes",
    })
end

--[[
    Draw normalized peak magnitudes and a playhead. Drag to seek in the full recording.
    Supply onIntervalChange for wheel zoom and Alt-drag panning as in ui.scope.
]]
function ui.waveform(props: WaveformProps): Element
    local view = signal.interval(props.interval)
    return native.waveformBars(signal.samples(props.peaks, view, false), math.clamp(props.value, 0, 1),
        signal.controls(props, view, props.onIntervalChange, props))
end

return table.freeze(ui)
