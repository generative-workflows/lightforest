export type Element = number

export type Gesture = userdata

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
type Track = { value: number, text: string? }
type Static = { read onClick: nil, read onDrag: nil }
export type DialProps = (Dial & Interactions) | (Dial & Static)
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
export type SliderProps = ValueProps & { text: string? }

return table.freeze({})
