export type Element = number
export type View = { build: () -> Element }
export type ButtonProps = { text: string, onClick: () -> () }
export type GridProps = { columns: number, children: {Element} }

type Native = {
    column: ({Element}) -> Element,
    grid: (number, {Element}) -> Element,
    text: (string) -> Element,
    button: (string, () -> ()) -> Element,
    notify: () -> (),
}

local native: Native = ...
local ui = {}

--[[ Creates text for the current build. ]]
function ui.text(text: string): Element
    return native.text(text)
end

--[[ Creates a button that invokes onClick in this view's VM. ]]
function ui.button(props: ButtonProps): Element
    return native.button(props.text, props.onClick)
end

--[[ Stacks the supplied elements vertically in order. ]]
function ui.column(children: {Element}): Element
    return native.column(children)
end

--[[ Arranges the children in rows with a fixed number of columns. ]]
function ui.grid(props: GridProps): Element
    return native.grid(props.columns, props.children)
end

--[[ Requests one rebuild when the current view callback returns. ]]
function ui.notify(): ()
    native.notify()
end

return table.freeze(ui)
