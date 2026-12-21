local ui = require("@lib/ui")
local scroll = require("./scroll")
local tabs = require("./internal/tabs")

export type Tab = tabs.Tab
export type TabsProps = tabs.TabsProps
type Header = tabs.Header
export type ItemProps = ui.Interactions & { text: string, selected: boolean }
export type SectionProps = ui.Dimensions & { title: string, children: {ui.Element} }
export type DisclosureProps = ui.Dimensions & {
    id: string,
    title: string,
    expanded: boolean,
    onToggle: (expanded: boolean) -> (),
    children: () -> {ui.Element},
    actions: ui.Element?,
}
export type FooterProps = ui.Dimensions & {
    id: string,
    scrollHandle: ui.ScrollHandle,
    children: {ui.Element},
    footer: ui.Element,
    footerHeight: number,
    onHeightChange: (event: ui.ValueEvent) -> (),
}

type Native = {
    navigationHeading: (string) -> ui.Element,
    navigationItem: Header,
    branchHeader: Header,
    groupHeader: Header,
    controlTab: Header,
    choiceTab: Header,
    controlStrip: () -> ui.Element,
    footerGrip: (ui.Props) -> ui.Element,
    footerPanel: ({ui.Element}, ui.Props?) -> ui.Element,
    navigationMessage: (string, ui.Props?) -> ui.Element,
    navigationStatus: (string, ui.Props?) -> ui.Element,
}

local native: Native = ...
local navigation = {}

--[[ Shows a single empty or loading row in a navigation list. ]]
function navigation.message(text: string, props: ui.Props?): ui.Element
    return native.navigationMessage(text, props)
end

--[[ Shows a monospaced status line below a navigation list. ]]
function navigation.status(text: string, props: ui.Props?): ui.Element
    return native.navigationStatus(text, props)
end

--[[ Shows a selectable navigation row. Keep selected in the view and update it from onClick. ]]
function navigation.item(props: ItemProps): ui.Element
    return native.navigationItem(props.text, props.selected, props)
end

--[[ Groups rows beneath a muted heading. Place sections inside a bounded scrolling column. ]]
function navigation.section(props: SectionProps): ui.Element
    return ui.column({
        native.navigationHeading(props.title),
        ui.column(props.children, { flex = "none" }),
    }, { width = props.width or "full", height = props.height, flex = props.flex or "none" })
end

local function disclosure(header: Header, indent: number, props: DisclosureProps): ui.Element
    local expanded, toggle = props.expanded, props.onToggle
    assert(type(toggle) == "function", "expected an onToggle function")
    local head = header(props.title, expanded, {
        id = props.id,
        flex = 1,
        onClick = function() toggle(not expanded) end,
    })
    local line = { head }
    if props.actions then table.insert(line, props.actions) end
    local rows = { ui.row(line, { flex = "none" }) }
    if expanded then
        local children = props.children()
        if indent > 0 then
            local space = ui.column({}, { width = indent, flex = "none" })
            table.insert(rows, ui.row({ space, ui.column(children, { flex = 1 }) }, { flex = "none" }))
        else
            table.move(children, 1, #children, #rows + 1, rows)
        end
    end
    return ui.column(rows, { width = props.width or "full", height = props.height, flex = props.flex or "none" })
end

--[[ Builds indented children only when expanded. Trailing actions stay outside the toggle target. ]]
function navigation.chevronBranch(props: DisclosureProps): ui.Element
    return disclosure(native.branchHeader, 16, props)
end

--[[ Groups controls under a disclosure button. Keep their values in the view while collapsed. ]]
function navigation.controlGroup(props: DisclosureProps): ui.Element
    return disclosure(native.groupHeader, 0, props)
end

--[[ Scroll compact outlined settings tabs horizontally. Optional trailing actions stay fixed. ]]
function navigation.controlTabs(props: TabsProps): ui.Element
    return ui.stack({
        native.controlStrip(),
        ui.positioned(tabs(native.controlTab, props, 0), { left = 0, top = 0, right = 0, bottom = 0 }),
    }, { width = props.width or "full", height = props.height or 28, flex = props.flex or "none" })
end

--[[ Underline the selected choice. Supply a scrollHandle to scroll instead of shrinking tabs. ]]
function navigation.choiceTabs(props: TabsProps): ui.Element
    return ui.column({ tabs(native.choiceTab, props, 1) }, {
        width = props.width or "full", height = props.height or 28, flex = props.flex or "none",
    })
end

local heights: { [ui.ScrollHandle]: number } = setmetatable({}, { __mode = "k" })
local starts: { [ui.Gesture]: number } = setmetatable({}, { __mode = "k" })

--[[
    Scroll a list above a resizable preview. Store event.value as footerHeight in pixels.
    The preview occupies at most 70% of the panel. Escape restores the requested height.
]]
function navigation.footer(props: FooterProps): ui.Element
    local handle = props.scrollHandle
    local measured = heights[handle]
    local id, change = props.id, props.onHeightChange
    assert(type(change) == "function", "expected an onHeightChange function")
    local requested = props.footerHeight
    assert(requested >= 0 and requested < math.huge, "expected a finite nonnegative footerHeight")
    local limit = if measured then measured * 0.7 else requested
    local height = math.min(requested, limit)
    local function resize(event: ui.DragEvent): ()
        local key = event.gesture
        if event.phase == "start" then starts[key] = requested end
        local initial = starts[key]
        if not initial then return end
        local value = initial
        if event.phase == "update" or event.phase == "end" then
            value = math.min(limit, math.max(32, math.min(initial, limit) + event.origin.y - event.position.y))
        end
        if event.phase == "end" or event.phase == "cancel" then starts[key] = nil end
        change({ id = id, phase = event.phase, value = value })
    end
    local body = scroll.bar({
        id = props.id .. "/list", scrollHandle = props.scrollHandle, children = props.children, flex = 1,
    })
    return ui.column({
        body,
        native.footerGrip({ id = props.id .. "/grip", onDrag = resize }),
        native.footerPanel({ props.footer }, { height = height }),
    }, {
        id = props.id, width = props.width or "full", height = props.height or "full", flex = props.flex,
        onSize = function(event)
            if heights[handle] ~= event.size.height then
                heights[handle] = event.size.height
                ui.notify()
            end
        end,
    })
end

return table.freeze(navigation)
