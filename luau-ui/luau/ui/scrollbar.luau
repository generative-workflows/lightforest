local types = require("./internal/types")

type Element = types.Element
type Props = types.Props
type Layout = ({Element}, Props?) -> Element
type Native = {
    read notify: () -> (),
    read column: Layout,
    read row: Layout,
    read stack: ({ read [number]: Element | types.Positioned }, Props?) -> Element,
    read scrollThumb: (types.Axis, boolean, Props) -> Element,
    read footerGrip: (Props) -> Element,
    read footerPanel: Layout,
}

-- A handle is private to one viewport and remains available during build,
-- when there is no event.currentTarget yet.
type Measurements = {
    frame: types.Bounds?,
    content: types.Bounds?,
    height: number?,
}
local measured: { [types.ScrollHandle]: Measurements } = setmetatable({}, { __mode = "k" })
local dragging: { [types.ScrollHandle]: types.Gesture } = setmetatable({}, { __mode = "kv" })
local grabs: { [types.Gesture]: number } = setmetatable({}, { __mode = "k" })
local starts: { [types.Gesture]: number } = setmetatable({}, { __mode = "k" })

local function measurements(handle: types.ScrollHandle): Measurements
    local state = measured[handle]
    if state then return state end
    assert(handle ~= nil, "keep one scrollHandle per scrollbar")
    local fresh: Measurements = {}
    measured[handle] = fresh
    return fresh
end

local function scrollbarTrack(
    native: Native, id: string, handle: types.ScrollHandle, axis: types.Axis,
    frame: types.Bounds, body: types.Bounds
): types.Positioned?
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

    local function drag(event: types.DragEvent): ()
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
        native.notify()
    end

    local grip = native.scrollThumb(axis, dragging[handle] ~= nil, {
        width = if vertical then nil else thumb, height = if vertical then thumb else nil,
    })
    local track = native.stack({ {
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

local scrolling = {}

function scrolling.bar(native: Native, props: types.ScrollbarProps): Element
    local axis = props.axis or "vertical"
    assert(axis == "vertical" or axis == "horizontal", "expected a vertical or horizontal scrollbar")
    local vertical = axis == "vertical"
    local id, handle = props.id, props.scrollHandle
    local state = measurements(handle)
    local function measure(event: types.BoundsEvent): ()
        if event.id == id then
            state.frame = event.bounds
        else
            state.content = event.bounds
        end
        if state.frame and state.content then native.notify() end
    end

    local layout: Layout = if vertical then native.column else native.row
    local content = layout(props.children, {
        id = id .. "/content", flex = "none", onBounds = measure,
        width = if vertical then "full" else nil, height = if vertical then nil else "full",
    })
    local viewport = layout({ content }, {
        id = id, width = "full", height = "full", scrollHandle = handle, onBounds = measure,
        overflowY = if vertical then "scroll" else "hidden",
        overflowX = if vertical then "hidden" else "scroll",
    })

    local layers: {Element | types.Positioned} = { viewport }
    local frame, body = state.frame, state.content
    if frame and body then
        local track = scrollbarTrack(native, id, handle, axis, frame, body)
        if track then table.insert(layers, track) end
    end
    return native.stack(layers, {
        width = props.width or "full", height = props.height or "full", flex = props.flex,
    })
end

function scrolling.footer(native: Native, props: types.NavigationFooterProps): Element
    local state = measurements(props.scrollHandle)
    local id, change = props.id, props.onHeightChange
    assert(type(change) == "function", "expected an onHeightChange function")
    local requested = props.footerHeight
    assert(requested >= 0 and requested < math.huge, "expected a finite nonnegative footerHeight")
    local limit = if state.height then state.height * 0.7 else requested
    local height = math.min(requested, limit)
    local function resize(event: types.DragEvent): ()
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
    local body = scrolling.bar(native, {
        id = props.id .. "/list", scrollHandle = props.scrollHandle, children = props.children, flex = 1,
    })
    return native.column({
        body,
        native.footerGrip({ id = props.id .. "/grip", onDrag = resize }),
        native.footerPanel({ props.footer }, { height = height }),
    }, {
        id = props.id, width = props.width or "full", height = props.height or "full", flex = props.flex,
        onSize = function(event)
            if state.height ~= event.size.height then
                state.height = event.size.height
                native.notify()
            end
        end,
    })
end

return table.freeze(scrolling)
