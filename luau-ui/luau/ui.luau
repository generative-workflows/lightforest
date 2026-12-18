export type Element = number
export type View = { build: () -> Element }

type Point = { x: number, y: number }
-- Positions are window pixels. Bounds and origin are fixed at press time.
-- Displacement is position minus origin. Removing the target ends delivery silently.
export type DragEvent = {
    id: string,
    phase: "start" | "update" | "end" | "cancel",
    origin: Point,
    position: Point,
    displacement: Point,
    bounds: { x: number, y: number, width: number, height: number },
    modifiers: { shift: boolean, control: boolean, alt: boolean, platform: boolean },
}

-- IDs are unique within a view. Queued events use the latest handler for that
-- mount. Removing the element ends the mount, even if its ID is reused later.
-- By default clicks bubble and a drag starts after two pixels of movement.
export type Interactions = {
    id: string,
    onClick: ((id: string) -> ())?,
    onDrag: ((event: DragEvent) -> ())?,
    dragStart: ("immediate" | "threshold")?,
    propagation: ("bubble" | "stop")?,
}
export type ButtonProps = Interactions & { text: string }
type Grid = { columns: number, children: {Element} }
export type GridProps = (Grid & Interactions) | (Grid & { read onClick: nil, read onDrag: nil })

type Native = {
    column: ({Element}, Interactions?) -> Element,
    grid: (GridProps) -> Element,
    text: (string, Interactions?) -> Element,
    button: (ButtonProps) -> Element,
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
