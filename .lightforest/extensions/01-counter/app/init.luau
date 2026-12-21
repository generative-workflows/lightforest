local app = require("@app/runtime")
local ui = require("@app/ui")

local viewsCreated = 0

local total = 0
local summary: app.RegisteredView

local function createCounter(_view: ui.ViewHandle): ui.View
    viewsCreated += 1
    local id = viewsCreated
    local count = 0

    local function build(): ui.Element
        return ui.button {
            id = "counter",
            text = `Counter {id}: {count}`,
            onClick = function()
                count += 1
                total += 1
                ui.notify()
                summary:notify()
            end,
        }
    end

    return { build = build }
end

local function createSummary(_view: ui.ViewHandle): ui.View
    return { build = function() return ui.title(`Total clicks: {total}`) end }
end

local function init(): ()
    app.registerView { id = "counter", name = "Counter", create = createCounter }
    summary = app.registerView {
        id = "summary",
        name = "Summary",
        description = "Clicks across all counters",
        create = createSummary,
    }
end

return { init = init }
