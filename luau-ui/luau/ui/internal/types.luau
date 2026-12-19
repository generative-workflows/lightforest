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

export type Interactions = {
    id: string,
    onClick: Listener<(id: string) -> ()>?,
    onScroll: Listener<(event: ScrollEvent) -> ()>?,
    onDrag: ((event: DragEvent) -> ())?,
    dragStart: ("immediate" | "threshold")?,
}

type Static = { read onClick: nil, read onScroll: nil, read onDrag: nil }
type Grid = { columns: number, children: {Element} }
type Dial = { value: number, diameter: number? }
type DialText = { label: string, readout: string }
type LabeledDial = DialText & { value: number }
type Track = { value: number, readout: string? }
type Progress = { value: number }
type LevelMeter = { value: number, peak: number?, readout: string }
type MediaPlaceholder = { status: "empty" | "loading" | "error", text: string }
export type GridProps = (Grid & Interactions) | (Grid & Static)
export type MediaPlaceholderProps = (MediaPlaceholder & Interactions) | (MediaPlaceholder & Static)
export type ProgressProps = (Progress & Interactions) | (Progress & Static)
export type LevelMeterProps = (LevelMeter & Interactions) | (LevelMeter & Static)
export type DialProps = (Dial & Interactions) | (Dial & Static)
export type LabeledDialProps = (LabeledDial & Interactions) | (LabeledDial & Static)
export type SliderTrackProps = (Track & Interactions) | (Track & Static)

export type ValueEvent = {
    id: string,
    phase: "start" | "update" | "end" | "cancel",
    value: number,
}

export type ValueProps = {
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
