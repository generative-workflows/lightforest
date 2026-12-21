local ui = require("./ui")

export type ViewSpec = {
    id: string,
    name: string,
    description: string?,
    icon: ui.Icon?,
    create: (ui.ViewHandle) -> ui.View,
}

--[[ notify requests a rebuild of every open instance of this view. ]]
export type RegisteredView = {
    notify: (self: RegisteredView) -> (),
}

type Native = {
    registerView: (ViewSpec) -> RegisteredView,
}

local native: Native = ...
local app = {}

--[[
    Registers a view during init. Its ID must be unique within the app.
    Opening the view calls create once for each new mount.
]]
function app.registerView(spec: ViewSpec): RegisteredView
    return native.registerView(spec)
end

return table.freeze(app)
