export type Element = number

export type Gesture = userdata
export type Icon = typeof(newproxy())

type Point = { x: number, y: number }
export type DragEvent = {
    gesture: Gesture,
    id: string,
    phase: "start" | "update" | "end" | "cancel",
    origin: Point,
    position: Point,
    bounds: { x: number, y: number, width: number, height: number },
    modifiers: { shift: boolean, control: boolean, alt: boolean, platform: boolean },
}

export type Interactions = {
    id: string,
    onClick: ((id: string) -> ())?,
    onDrag: ((event: DragEvent) -> ())?,
    dragStart: ("immediate" | "threshold")?,
    propagation: ("bubble" | "stop")?,
}
type Dial = { value: number, diameter: number? }
type DialText = { label: string, readout: string }
type LabeledDial = DialText & { value: number }
type Track = { value: number, readout: string? }
type Static = { read onClick: nil, read onDrag: nil }
type Progress = { value: number }
type LevelMeter = { value: number, peak: number?, readout: string }
type MediaPlaceholder = { status: "empty" | "loading" | "error", text: string }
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
    propagation: ("bubble" | "stop")?,
}

export type KnobProps = ValueProps & { diameter: number? }
export type LabeledKnobProps = ValueProps & DialText
export type SliderProps = ValueProps & { readout: string? }

return table.freeze({})
