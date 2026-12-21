local ui = require("@lib/ui")

export type Tab = { id: string, text: string }
export type TabsProps = ui.Dimensions & {
    id: string,
    items: {Tab},
    selected: string,
    onSelect: (id: string) -> (),
    actions: ui.Element?,
    scrollHandle: ui.ScrollHandle?,
}

export type Header = (string, boolean, ui.Props) -> ui.Element

local function tabs(tab: Header, props: TabsProps, gap: number): ui.Element
    local items = {}
    local select = props.onSelect
    assert(type(select) == "function", "expected an onSelect function")
    for _, item in props.items do
        if gap > 0 and #items > 0 then table.insert(items, ui.column({}, { width = gap, flex = "none" })) end
        local key = item.id
        table.insert(items, tab(item.text, key == props.selected, {
            id = props.id .. "/tab/" .. key, height = "full",
            flex = if props.scrollHandle then "none" else nil,
            onClick = function() select(key) end,
        }))
    end
    local row = { ui.row(items, {
        id = props.id, scrollHandle = props.scrollHandle,
        height = "full", flex = 1, overflowX = "scroll", overflowY = "hidden",
    }) }
    if props.actions then table.insert(row, props.actions) end
    return ui.row(row, { width = "full", height = "full" })
end

return tabs
