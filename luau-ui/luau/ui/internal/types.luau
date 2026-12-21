export type Element = number

export type Target = typeof(newproxy())
export type Gesture = typeof(newproxy())
export type Icon = typeof(newproxy())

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

export type Length = number | "full"
export type Flex = number | "auto" | "none"
export type Overflow = "visible" | "clip" | "hidden" | "scroll"
type Dimensions = {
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

export type Interactions = Layout & InteractionsFor<string>
export type Props = Layout & InteractionsFor<string?>

type Grid = { columns: Columns, children: {Element} }
type Dial = { value: number, diameter: number? }
type DialText = { label: string, readout: string }
type LabeledDial = DialText & { value: number }
type Track = { value: number, readout: string? }
type Progress = { value: number }
type LevelMeter = { value: number, peak: number?, readout: string }
type MediaPlaceholder = { status: "empty" | "loading" | "error", text: string }
export type GridProps = Grid & Props
export type MediaPlaceholderProps = MediaPlaceholder & Props
export type ProgressProps = Progress & Props
export type LevelMeterProps = LevelMeter & Props
export type DialProps = Dial & Props
export type LabeledDialProps = LabeledDial & Props
export type SliderTrackProps = Track & Props

export type ValueEvent = {
    id: string,
    phase: "start" | "update" | "end" | "cancel",
    value: number,
}

export type ValueProps = Layout & {
    id: string,
    value: number,
    min: number?,
    max: number?,
    onValueChange: (event: ValueEvent) -> (),
}

export type KnobProps = ValueProps & { diameter: number? }
export type LabeledKnobProps = ValueProps & DialText
export type SliderProps = ValueProps & { readout: string? }

export type NavigationItemProps = Interactions & { text: string, selected: boolean }
export type NavigationSectionProps = Dimensions & { title: string, children: {Element} }
export type DisclosureProps = Dimensions & {
    id: string,
    title: string,
    expanded: boolean,
    onToggle: (expanded: boolean) -> (),
    children: () -> {Element},
    actions: Element?,
}
export type Tab = { id: string, text: string }
export type TabsProps = Dimensions & {
    id: string,
    items: {Tab},
    selected: string,
    onSelect: (id: string) -> (),
    actions: Element?,
    scrollHandle: ScrollHandle?,
}

export type Axis = "vertical" | "horizontal"
export type ScrollbarProps = Dimensions & {
    id: string,
    scrollHandle: ScrollHandle,
    children: {Element},
    axis: Axis?,
}
export type NavigationFooterProps = Dimensions & {
    id: string,
    scrollHandle: ScrollHandle,
    children: {Element},
    footer: Element,
    footerHeight: number,
    onHeightChange: (event: ValueEvent) -> (),
}

export type Interval = { read start: number, read span: number }
export type IntervalEvent = {
    id: string,
    phase: "start" | "update" | "end" | "cancel",
    interval: Interval,
}
export type SignalProps = Layout & {
    id: string,
    interval: Interval?,
    onIntervalChange: ((event: IntervalEvent) -> ())?,
}
export type ScopeProps = SignalProps & { samples: {number} }
export type Channel = { values: {number}, color: number }
export type SpectrumProps = SignalProps & {
    channels: {Channel},
    formatFrequency: ((fraction: number) -> string)?,
}
type Seek = {
    value: number,
    onValueChange: (event: ValueEvent) -> (),
}
export type PlayheadProps = Layout & Seek & { id: string }
export type WaveformProps = SignalProps & Seek & { peaks: {number} }

export type TimeScaleProps = Props & { labels: {string} }
export type TrackGridProps = Props & { divisions: number, content: Element? }
export type LineProps = ProgressProps & { cap: boolean? }
type Heading = { text: string, color: number, selected: boolean? }
export type TrackHeadingProps = Props & Heading
export type ClipFaceProps = TrackHeadingProps & { preview: Element?, fadeIn: number?, fadeOut: number? }
export type EnvelopeProps = Props & { peaks: {number}, color: number, interval: Interval? }
export type KeyCurveProps = Props & { points: {Point}, color: number }
export type RangeTrackProps = Props & { start: number, finish: number }

export type TimelineRulerProps = SignalProps & Seek & {
    frames: number, frameRate: number?, divisions: number?,
}
export type TimelinePlayheadProps = Layout & { interval: Interval?, value: number, cap: boolean? }
export type TrackHeaderProps = Dimensions & Heading & {
    id: string, onSelect: (id: string) -> (),
    muted: boolean?, onMuteChange: ((muted: boolean) -> ())?,
}
export type Clip = {
    start: number, length: number,
    offset: number?, sourceLength: number?,
    fadeIn: number?, fadeOut: number?,
}
export type ClipEvent = {
    id: string, phase: "start" | "update" | "end" | "cancel",
    edit: "move" | "trimStart" | "trimEnd" | "slip", clip: Clip,
}
export type ClipItem = Heading & {
    id: string, clip: Clip, peaks: {number}?, locked: boolean?,
}
type Editing = {
    frames: number, interval: Interval?, snap: number?, onClipChange: ((event: ClipEvent) -> ())?,
}
export type ClipBlockProps = ClipItem & Editing
export type ClipWaveformProps = Dimensions & {
    clip: Clip, peaks: {number}, color: number,
}
export type TrackLaneProps = Dimensions & Editing & {
    id: string, onIntervalChange: ((event: IntervalEvent) -> ())?,
    clips: {ClipItem}?, divisions: number?, value: number?, children: {Element}?,
}
export type Key = { frame: number, value: number }
export type KeyEvent = {
    id: string, phase: "start" | "update" | "end" | "cancel",
    index: number, key: Key,
}
export type KeyLaneProps = Layout & {
    id: string, frames: number, interval: Interval?, keys: {Key}, color: number,
    onKeyChange: (event: KeyEvent) -> (),
}
export type PlaybackRange = { start: number, finish: number }
export type RangeEvent = {
    id: string, phase: "start" | "update" | "end" | "cancel", range: PlaybackRange,
}
export type PlaybackRangeProps = Layout & {
    id: string, frames: number, range: PlaybackRange, onRangeChange: (event: RangeEvent) -> (),
}
export type TimecodeProps = Layout & {
    id: string, frames: number, frameRate: number?, value: number, onValueChange: (event: ValueEvent) -> (),
}
export type PlaybackAction = "first" | "previous" | "toggle" | "next" | "last"
export type PlaybackControlsProps = Dimensions & {
    id: string, playing: boolean, onAction: (action: PlaybackAction) -> (),
}
export type PlaybackModeProps = Dimensions & {
    id: string, loop: boolean, onChange: (loop: boolean) -> (),
}
export type RulerUnitsProps = Dimensions & {
    id: string, seconds: boolean, onChange: (seconds: boolean) -> (),
}
export type InOutReadoutProps = Dimensions & { range: PlaybackRange, frameRate: number? }

return table.freeze({})
