local ui = require("@lib/ui")

local samples = {}

export type Samples = {
    values: {number},
    first: number,
    total: number,
    start: number,
    span: number,
}

-- Keep the original coordinates so that a partially visible bin stays clipped.
-- A trace has one fewer interval than samples and needs both endpoint samples.
function samples.slice(values: {number}, view: ui.Interval, trace: boolean): Samples
    local total = #values
    local first = 0
    if view.span < 1 and total > 0 then
        local count = if trace then total - 1 else total
        first = math.floor(view.start * count)
        local last = math.ceil((view.start + view.span) * count) + (if trace then 1 else 0)
        values = table.move(values, first + 1, math.min(last, total), 1, {})
    end
    return { values = values, first = first, total = total, start = view.start, span = view.span }
end

return table.freeze(samples)
