local icons = require("./icons")

export type Element = number

--[[ A weak reference to one mount. notify does nothing after it closes. ]]
export type ViewHandle = { notify: (self: ViewHandle) -> () }

--[[ dispose releases resources when the view closes while the app is running. ]]
export type View = { build: () -> Element, dispose: (() -> ())? }

--[[ An opaque value from an icon set, such as icons.tabler.play. ]]
export type Icon = icons.Icon

--[[ A shared preview. current returns nil until the first image is presented. ]]
export type Surface = {
    read present: (self: Surface, image: NativeImage) -> (),
    read current: (self: Surface) -> NativeImage?,
}

--[[
    An opaque key shared by events from one mounted element. It survives
    rebuilds while the ID remains in the view. Removing the element releases
    the key, so a weak-keyed table can keep state for the element's lifetime.
]]
export type Target = typeof(newproxy())

--[[
    An opaque key for one drag. Every event in the drag shares this key across
    rebuilds. Use it in a weak-keyed table to keep temporary state. Removing
    the target or its listener ends delivery silently and releases the VM's key.
]]
export type Gesture = typeof(newproxy())

export type Point = { x: number, y: number }
export type Size = { read width: number, read height: number }
export type Bounds = Size & { read x: number, read y: number }
export type SizeEvent = { id: string, currentTarget: Target, size: Size }
export type BoundsEvent = { id: string, currentTarget: Target, bounds: Bounds }

export type Modifiers = {
    shift: boolean,
    control: boolean,
    alt: boolean,
    platform: boolean,
    ["function"]: boolean,
}

--[[
    A raw drag sample. The gesture key identifies this drag across rebuilds.
    Positions are in window pixels. Subtract the initial press (origin)
    from position on each axis to get total movement. Modifiers describe
    the keys held for this sample.
]]
export type DragEvent = {
    gesture: Gesture,
    id: string,
    currentTarget: Target,
    phase: "start" | "update" | "end" | "cancel",
    origin: Point,
    position: Point,
    modifiers: Modifiers,
}

export type WheelDelta = Point & { unit: "pixels" | "lines" }
export type TouchPhase = "started" | "moved" | "ended" | "cancelled"
export type WheelSource = "pointer" | "touch"

--[[
    onWheel reports input even if the content stays still. Position is in
    window pixels. Delta keeps both axes and the original units. Wheels and
    trackpads use the "pointer" source. A wheel may send only "moved" samples.
]]
export type WheelEvent = {
    id: string,
    currentTarget: Target,
    position: Point,
    delta: WheelDelta,
    modifiers: Modifiers,
    touchPhase: TouchPhase,
    source: WheelSource,
}

export type ScrollHandle = {
    read scrollTo: (self: ScrollHandle, position: Point) -> (),
    read scrollToBottom: (self: ScrollHandle) -> (),
}

export type Stopped<T> = { read handler: T, read propagation: "stop" }
type Listener<T> = T | Stopped<T>

type InteractionsFor<Id> = {
    read id: Id,
    read scrollHandle: ScrollHandle?,
    onSize: ((event: SizeEvent) -> ())?,
    onBounds: ((event: BoundsEvent) -> ())?,
    onClick: Listener<(id: string, currentTarget: Target) -> ()>?,
    onWheel: Listener<(event: WheelEvent) -> ()>?,
    onDrag: ((event: DragEvent) -> ())?,
    dragStart: ("immediate" | "threshold")?,
}

--[[ Dimensions are in pixels. "full" uses the parent's entire dimension. ]]
export type Length = number | "full"

--[[
    In a row or column, a positive weight shares the remaining space with
    other flexible children. "auto" grows or shrinks from the natural size.
    "none" keeps the requested size.
]]
export type Flex = number | "auto" | "none"

--[[
    Omitted axes keep the element's style, normally "visible". "clip" masks
    overflow while preserving the natural minimum size. "hidden" also allows
    shrinking. "scroll" enables native scrolling without drawing a scrollbar.
    Give the container a bounded size and use flex = "none" on children that
    should keep their size.
]]
export type Overflow = "visible" | "clip" | "hidden" | "scroll"
export type Dimensions = {
    read width: Length?,
    read height: Length?,
    read flex: Flex?,
}
export type Layout = Dimensions & {
    read overflowX: Overflow?,
    read overflowY: Overflow?,
}
export type Insets = { top: number?, right: number?, bottom: number?, left: number? }
export type Positioned = { read child: Element, read insets: Insets }
export type Columns = number | { read minWidth: number }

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
export type Interactions = Layout & InteractionsFor<string>
export type Props = Layout & InteractionsFor<string?>

--[[
    A knob or slider proposal with the control ID, phase, and value in the
    supplied range. The "start" and "cancel" phases carry the starting value.
    Use "update" for live feedback and "end" to commit a change.
]]
export type ValueEvent = {
    id: string,
    phase: "start" | "update" | "end" | "cancel",
    value: number,
}

export type Interval = { read start: number, read span: number }
export type IntervalEvent = {
    id: string,
    phase: "start" | "update" | "end" | "cancel",
    interval: Interval,
}

export type GridProps = Props & { columns: Columns, children: {Element} }
export type ButtonProps = Interactions & { text: string }
export type ProgressProps = Props & { value: number }
export type LevelMeterProps = Props & { value: number, peak: number?, readout: string }
export type MediaPlaceholderProps = Props & { status: "empty" | "loading" | "error", text: string }
type Layers = { read [number]: Element | Positioned }

type Native = {
    row: ({Element}, Props?) -> Element,
    column: ({Element}, Props?) -> Element,
    scrollHandle: () -> ScrollHandle,
    stack: (Layers, Props?) -> Element,
    grid: (GridProps) -> Element,
    text: (string, Props?) -> Element,
    title: (string, Props?) -> Element,
    label: (string, Props?) -> Element,
    caption: (string, Props?) -> Element,
    sigil: (number, Props?) -> Element,
    icon: (Icon, number?, Layout?) -> Element,
    surface: () -> Surface,
    image: (NativeImage | Surface, Props?) -> Element,
    elapsedTime: (number, Props?) -> Element,
    mediaPlaceholder: (MediaPlaceholderProps) -> Element,
    rule: (Props?) -> Element,
    progress: (ProgressProps) -> Element,
    levelMeter: (LevelMeterProps) -> Element,
    button: (ButtonProps) -> Element,
    notify: () -> (),
}

local native: Native = ...
local ui = {}

--[[
    Wrap an onClick or onWheel handler to stop that event from bubbling
    to ancestors. Stopping a click still allows a parent drag to start.
    Stopping a wheel event still allows this element to scroll.
]]
function ui.stopEvent<A...>(handler: (A...) -> ()): Stopped<(A...) -> ()>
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

--[[ Draws the Lightforest mark at the requested visible size in pixels. ]]
function ui.sigil(size: number, props: Props?): Element
    return native.sigil(size, props)
end

--[[ Draws an icon from @app/icons. Size defaults to half the theme's control height. ]]
function ui.icon(glyph: Icon, size: number?, layout: Layout?): Element
    return native.icon(glyph, size, layout)
end

--[[ Creates an empty surface. Presenting an image updates every view displaying it. ]]
function ui.surface(): Surface
    return native.surface()
end

--[[ Displays an image or follows a surface without rebuilding the view. ]]
function ui.image(source: NativeImage | Surface, props: Props?): Element
    return native.image(source, props)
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

--[[ Creates a keyed button. Its click handler receives (id, currentTarget). ]]
function ui.button(props: ButtonProps): Element
    return native.button(props)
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

return table.freeze(ui)
