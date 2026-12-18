export type Element = number
export type View = { build: () -> Element }
export type ButtonProps = { text: string, onClick: () -> () }

type Native = {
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

--[[ Requests one rebuild when the current view callback returns. ]]
function ui.notify(): ()
    native.notify()
end

return table.freeze(ui)
