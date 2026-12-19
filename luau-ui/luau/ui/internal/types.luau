export type Element = number

export type Gesture = typeof(newproxy())
export type Icon = typeof(newproxy())

export type Point = { x: number, y: number }
export type Bounds = Point & { width: number, height: number }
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
    phase: "start" | "update" | "end" | "cancel",
    origin: Point,
    position: Point,
    bounds: Bounds,
    modifiers: Modifiers,
}

export type ScrollDelta = Point & { unit: "pixels" | "lines" }
export type TouchPhase = "started" | "moved" | "ended" | "cancelled"
export type ScrollSource = "pointer" | "touch"

export type ScrollEvent = {
    id: string,
    bounds: Bounds,
    position: Point,
    delta: ScrollDelta,
    modifiers: Modifiers,
    touchPhase: TouchPhase,
    source: ScrollSource,
}

export type Stopped<T> = { read handler: T, read propagation: "stop" }
type Listener<T> = T | Stopped<T>

type Listeners<Id> = {
    read id: Id,
    onClick: Listener<(id: string) -> ()>?,
    onScroll: Listener<(event: ScrollEvent) -> ()>?,
}

type Drag = {
    onDrag: ((event: DragEvent) -> ())?,
    dragStart: ("immediate" | "threshold")?,
}

export type Length = number | "full"
export type Flex = number | "auto" | "none"
export type Layout = { read width: Length?, read height: Length?, read flex: Flex? }
export type Insets = { top: number?, right: number?, bottom: number?, left: number? }
export type Positioned = { read child: Element, read insets: Insets }
export type Columns = number | { read minWidth: number }

export type ScrollProps = Layout & Listeners<string>
export type Interactions = Layout & Listeners<string> & Drag
export type Props = Layout & Listeners<string?> & Drag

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
    onChange: (event: ValueEvent) -> (),
}

export type KnobProps = ValueProps & { diameter: number? }
export type LabeledKnobProps = ValueProps & DialText
export type SliderProps = ValueProps & { readout: string? }

return table.freeze({})
