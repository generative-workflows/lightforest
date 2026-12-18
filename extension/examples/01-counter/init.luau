local ui = require("@extension/ui")

local viewsCreated = 0

local function init(): ()
end

local function createView(): ui.View
    viewsCreated += 1
    local id = viewsCreated
    local count = 0

    local function build(): ui.Element
        return ui.button {
            id = "counter",
            text = `Counter {id}: {count}`,
            onClick = function()
                count += 1
                ui.notify()
            end,
        }
    end

    return { build = build }
end

return { init = init, createView = createView }
