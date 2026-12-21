local ui = require("@lib/ui")

export type Axis = "vertical" | "horizontal"
export type ScrollbarProps = ui.Dimensions & {
    id: string,
    scrollHandle: ui.ScrollHandle,
    children: {ui.Element},
    axis: Axis?,
}

type Layout = ({ui.Element}, ui.Props?) -> ui.Element

type Native = {
    scrollThumb: (Axis, boolean, ui.Props) -> ui.Element,
}

local native: Native = ...
local scroll = {}

-- A handle is private to one viewport and remains available during build,
-- when there is no event.currentTarget yet.
type Measurements = {
    frame: ui.Bounds?,
    content: ui.Bounds?,
}
local measured: { [ui.ScrollHandle]: Measurements } = setmetatable({}, { __mode = "k" })
local dragging: { [ui.ScrollHandle]: ui.Gesture } = setmetatable({}, { __mode = "kv" })
local grabs: { [ui.Gesture]: number } = setmetatable({}, { __mode = "k" })
local starts: { [ui.Gesture]: number } = setmetatable({}, { __mode = "k" })

local function measurements(handle: ui.ScrollHandle): Measurements
    local state = measured[handle]
    if state then return state end
    assert(handle ~= nil, "keep one scrollHandle per scrollbar")
    local fresh: Measurements = {}
    measured[handle] = fresh
    return fresh
end

local function scrollbarTrack(
    id: string, handle: ui.ScrollHandle, axis: Axis,
    frame: ui.Bounds, body: ui.Bounds
): ui.Positioned?
    local vertical = axis == "vertical"
    local length = if vertical then frame.height else frame.width
    local extent = if vertical then body.height else body.width
    local origin = if vertical then frame.y else frame.x
    local offset = origin - (if vertical then body.y else body.x)
    if extent <= length or length <= 0 then return nil end

    -- With a minimum thumb length, content and thumb travel no longer
    -- have the same ratio as viewport and content size.
    local thumb = math.min(length, math.max(22, length * length / extent))
    local scale = (length - thumb) / (extent - length)
    local top = math.clamp(offset * scale, 0, length - thumb)

    local function drag(event: ui.DragEvent): ()
        local key = event.gesture
        if event.phase == "start" then
            starts[key] = offset
            dragging[handle] = key
            local start = if vertical then event.origin.y else event.origin.x
            local grab = start - origin - top
            grabs[key] = if grab >= 0 and grab <= thumb then grab else thumb * 0.5
        end
        local initial = starts[key]
        if not initial then return end
        local p = if vertical then event.position.y else event.position.x
        local value = if scale > 0 then (p - origin - grabs[key]) / scale else initial
        if event.phase == "cancel" then value = initial end
        if event.phase == "end" or event.phase == "cancel" then
            dragging[handle] = nil
            grabs[key] = nil
            starts[key] = nil
        end
        value = math.clamp(value, 0, extent - length)
        handle:scrollTo(if vertical then { x = 0, y = value } else { x = value, y = 0 })
        ui.notify()
    end

    local grip = native.scrollThumb(axis, dragging[handle] ~= nil, {
        width = if vertical then nil else thumb, height = if vertical then thumb else nil,
    })
    local track = ui.stack({ {
        child = grip,
        insets = if vertical then { top = top, right = 0 } else { left = top, bottom = 0 },
    } }, {
        id = id .. "/track", dragStart = "immediate", onDrag = drag,
        width = if vertical then 10 else nil, height = if vertical then nil else 10,
    })
    return {
        child = track,
        insets = if vertical then { top = 0, right = 0, bottom = 0 } else { left = 0, right = 0, bottom = 0 },
    }
end

--[[
    Scroll children vertically or horizontally with a draggable thumb. Keep a separate
    ui.scrollHandle() per scrollbar across builds. The default axis is vertical.
]]
function scroll.bar(props: ScrollbarProps): ui.Element
    local axis = props.axis or "vertical"
    assert(axis == "vertical" or axis == "horizontal", "expected a vertical or horizontal scrollbar")
    local vertical = axis == "vertical"
    local id, handle = props.id, props.scrollHandle
    local state = measurements(handle)
    local function measure(event: ui.BoundsEvent): ()
        if event.id == id then
            state.frame = event.bounds
        else
            state.content = event.bounds
        end
        if state.frame and state.content then ui.notify() end
    end

    local layout: Layout = if vertical then ui.column else ui.row
    local content = layout(props.children, {
        id = id .. "/content", flex = "none", onBounds = measure,
        width = if vertical then "full" else nil, height = if vertical then nil else "full",
    })
    local viewport = layout({ content }, {
        id = id, width = "full", height = "full", scrollHandle = handle, onBounds = measure,
        overflowY = if vertical then "scroll" else "hidden",
        overflowX = if vertical then "hidden" else "scroll",
    })

    local layers: {ui.Element | ui.Positioned} = { viewport }
    local frame, body = state.frame, state.content
    if frame and body then
        local track = scrollbarTrack(id, handle, axis, frame, body)
        if track then table.insert(layers, track) end
    end
    return ui.stack(layers, {
        width = props.width or "full", height = props.height or "full", flex = props.flex,
    })
end

return table.freeze(scroll)
