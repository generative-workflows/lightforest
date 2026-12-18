local ui = require("@extension/ui")

-- Counts include the root and all nested containers.
local function textColumn(size: number): ui.View
    local function build(): ui.Element
        local children = table.create(size - 1) :: {ui.Element}
        for i = 1, size - 1 do
            children[i] = ui.text("Label")
        end
        return ui.column(children)
    end
    return { build = build }
end

local function buttonGrid(size: number): ui.View
    local selected = 0
    local function build(): ui.Element
        local children = table.create(size - 1) :: {ui.Element}
        for i = 1, size - 1 do
            children[i] = ui.button {
                id = tostring(i),
                text = if selected == i then "Selected" else "Select",
                onClick = function()
                    selected = i
                    ui.notify()
                end,
            }
        end
        return ui.grid { columns = 10, children = children }
    end
    return { build = build }
end

local function mixedGrid(size: number): ui.View
    local selected = 0
    local function build(): ui.Element
        -- Each card contributes a column, a label, and a button.
        local cards = (size - 1) / 3
        local children = table.create(cards) :: {ui.Element}
        for i = 1, cards do
            children[i] = ui.column {
                ui.text("Label"),
                ui.button {
                    id = tostring(i),
                    text = if selected == i then "Selected" else "Select",
                    onClick = function()
                        selected = i
                        ui.notify()
                    end,
                },
            }
        end
        return ui.grid { columns = 10, children = children }
    end
    return { build = build }
end

return { textColumn = textColumn, buttonGrid = buttonGrid, mixedGrid = mixedGrid }
