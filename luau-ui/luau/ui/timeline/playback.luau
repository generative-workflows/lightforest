local ui = require("@lib/ui")
local icons = require("@lib/icons")
local value = require("@lib/ui/internal/value")
local viewport = require("@lib/ui/internal/viewport")

export type RangeTrackProps = ui.Props & { start: number, finish: number }
export type PlaybackRange = { start: number, finish: number }
export type RangeEvent = {
    id: string, phase: "start" | "update" | "end" | "cancel", range: PlaybackRange,
}
export type PlaybackRangeProps = ui.Layout & {
    id: string, frames: number, range: PlaybackRange, onRangeChange: (event: RangeEvent) -> (),
}
export type TimecodeProps = ui.Layout & {
    id: string, frames: number, frameRate: number?, value: number, onValueChange: (event: ui.ValueEvent) -> (),
}
export type PlaybackAction = "first" | "previous" | "toggle" | "next" | "last"
export type PlaybackControlsProps = ui.Dimensions & {
    id: string, playing: boolean, onAction: (action: PlaybackAction) -> (),
}
export type PlaybackModeProps = ui.Dimensions & {
    id: string, loop: boolean, onChange: (loop: boolean) -> (),
}
export type RulerUnitsProps = ui.Dimensions & {
    id: string, seconds: boolean, onChange: (seconds: boolean) -> (),
}
export type InOutReadoutProps = ui.Dimensions & { range: PlaybackRange, frameRate: number? }

local playback = {}

function playback.formatFrame(frame: number, rate: number?, clock: boolean): string
    if not rate then return tostring(frame) end
    assert(rate > 0 and rate % 1 == 0, "expected a positive integer frame rate")
    local seconds = math.floor(frame / rate)
    local digits = math.max(2, #tostring(rate - 1))
    local suffix = string.format("%0" .. digits .. "d", frame % rate)
    if not clock then return tostring(seconds) .. ":" .. suffix end
    return string.format("%02d:%02d:%02d:", math.floor(seconds / 3600), math.floor(seconds / 60) % 60, seconds % 60) .. suffix
end

type RangeDrag = { initial: PlaybackRange, left: boolean, frames: number, framesPerPixel: number }
local rangeDrags: { [ui.Gesture]: RangeDrag } = setmetatable({}, { __mode = "k" })

function playback.range(track: (RangeTrackProps) -> ui.Element, props: PlaybackRangeProps): ui.Element
    local frames, range, change = props.frames, props.range, props.onRangeChange
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local start, finish = range.start, range.finish
    assert(start % 1 == 0 and finish % 1 == 0 and start >= 0 and start < finish and finish <= frames,
        "expected a nonempty playback range within the timeline")
    assert(type(change) == "function", "expected an onRangeChange function")
    local function drag(event: ui.DragEvent): ()
        local key = event.gesture
        if event.phase == "start" then
            local b = viewport.bounds(event.currentTarget)
            if not b or b.width <= 0 or b.height <= 0 then return end
            local x = event.origin.x - b.x
            local a, z = math.abs(x - start / frames * b.width), math.abs(x - finish / frames * b.width)
            if math.min(a, z) > 9 then return end
            rangeDrags[key] = {
                initial = table.clone(range), left = a <= z, frames = frames, framesPerPixel = frames / b.width,
            }
        end
        local state = rangeDrags[key]
        if not state then return end
        local nextRange = table.clone(state.initial)
        if event.phase == "update" or event.phase == "end" then
            local dt = math.round((event.position.x - event.origin.x) * state.framesPerPixel)
            if state.left then
                nextRange.start = math.clamp(nextRange.start + dt, 0, nextRange.finish - 1)
            else
                nextRange.finish = math.clamp(nextRange.finish + dt, nextRange.start + 1, state.frames)
            end
        end
        if event.phase == "end" or event.phase == "cancel" then rangeDrags[key] = nil end
        change({ id = event.id, phase = event.phase, range = nextRange })
    end
    return track {
        id = props.id, width = props.width, height = props.height, flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY,
        start = start / frames, finish = finish / frames,
        dragStart = "immediate", onBounds = viewport.measure, onDrag = drag,
    }
end

function playback.clock(readout: (string, ui.Props?) -> ui.Element, props: TimecodeProps): ui.Element
    local frames = props.frames
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local function movement(event: ui.DragEvent): number
        return (event.position.x - event.origin.x) / frames
    end
    local change = props.onValueChange
    assert(type(change) == "function", "expected an onValueChange function")
    local fraction, onDrag = value.bind({
        id = props.id, value = props.value,
        onValueChange = function(e)
            if e.phase == "update" or e.phase == "end" then e.value = math.round(e.value * frames) / frames end
            change(e)
        end,
    }, movement)
    return readout(playback.formatFrame(math.round(fraction * frames), props.frameRate, true), {
        id = props.id, onDrag = onDrag, dragStart = "immediate", width = props.width,
        height = props.height, flex = props.flex, overflowX = props.overflowX, overflowY = props.overflowY,
    })
end

function playback.controls(buttonFace: (ui.Icon, boolean, ui.Props) -> ui.Element, props: PlaybackControlsProps): ui.Element
    local action = props.onAction
    assert(type(action) == "function", "expected an onAction function")
    local buttons = {}
    local function button(name: PlaybackAction, icon: ui.Icon): ()
        if #buttons > 0 then table.insert(buttons, ui.column({}, { width = 4, flex = "none" })) end
        table.insert(buttons, buttonFace(icon, name == "toggle", {
            id = props.id .. "/" .. name,
            onClick = function() action(name) end,
        }))
    end
    button("first", icons.lightforest.skipBack)
    button("previous", icons.tabler.minus)
    button("toggle", if props.playing then icons.tabler.pause else icons.tabler.play)
    button("next", icons.tabler.plus)
    button("last", icons.lightforest.skipForward)
    return ui.row(buttons, { width = props.width, height = props.height or 32, flex = props.flex or "none" })
end

function playback.readout(draw: (string, string, ui.Props) -> ui.Element, props: InOutReadoutProps): ui.Element
    return draw(
        playback.formatFrame(props.range.start, props.frameRate, false),
        playback.formatFrame(props.range.finish, props.frameRate, false),
        { width = props.width, height = props.height or 32, flex = props.flex or "none" }
    )
end

return table.freeze(playback)
