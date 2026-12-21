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
export type Layout = {
    read width: Length?,
    read height: Length?,
    read flex: Flex?,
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

return table.freeze({})
