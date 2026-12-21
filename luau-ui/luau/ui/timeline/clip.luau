local ui = require("@lib/ui")
local viewport = require("@lib/ui/internal/viewport")
local samples = require("@lib/ui/internal/samples")

export type Heading = { text: string, color: number, selected: boolean? }
export type ClipFaceProps = ui.Props & Heading & { preview: ui.Element?, fadeIn: number?, fadeOut: number? }
export type EnvelopeProps = ui.Props & { peaks: {number}, color: number, interval: ui.Interval? }
export type Clip = {
    start: number, length: number,
    offset: number?, sourceLength: number?,
    fadeIn: number?, fadeOut: number?,
}
export type ClipEvent = {
    id: string, phase: "start" | "update" | "end" | "cancel",
    edit: "move" | "trimStart" | "trimEnd" | "slip", clip: Clip,
}
export type ClipItem = Heading & {
    id: string, clip: Clip, peaks: {number}?, locked: boolean?,
}
export type Editing = {
    frames: number, interval: ui.Interval?, snap: number?, onClipChange: ((event: ClipEvent) -> ())?,
}
export type ClipBlockProps = ClipItem & Editing
export type ClipWaveformProps = ui.Dimensions & {
    clip: Clip, peaks: {number}, color: number,
}

type Envelope = (EnvelopeProps) -> ui.Element
type Face = (ClipFaceProps) -> ui.Element

type Drag = {
    initial: Clip, edit: "move" | "trimStart" | "trimEnd" | "slip",
    frames: number, snap: number, framesPerPixel: number,
}
local drags: { [ui.Gesture]: Drag } = setmetatable({}, { __mode = "k" })
local clip = {}
local function nonnegative(n: number): boolean
    return n >= 0 and n % 1 == 0
end

local function validate(c: Clip): ()
    assert(c.length > 0 and c.length % 1 == 0, "expected a positive whole clip length")
    assert(nonnegative(c.start), "expected a nonnegative start frame")
    local offset = c.offset or 0
    assert(nonnegative(offset) and (offset == 0 or c.sourceLength), "expected an offset within a source")
    if c.sourceLength then
        assert(nonnegative(c.sourceLength) and offset + c.length <= c.sourceLength, "clip exceeds its source")
    end
    local a, b = c.fadeIn or 0, c.fadeOut or 0
    assert(nonnegative(a) and nonnegative(b) and a + b <= c.length, "invalid clip fades")
end

local function proposal(drag: Drag, delta: number): Clip
    local c = drag.initial
    local nextClip = table.clone(c)
    local offset, finish = c.offset or 0, c.start + c.length
    if drag.edit == "move" then
        nextClip.start = math.clamp(c.start + delta, 0, drag.frames - c.length)
    elseif drag.edit == "slip" and c.sourceLength then
        nextClip.offset = math.clamp(offset + delta, 0, c.sourceLength - c.length)
    elseif drag.edit == "trimStart" then
        local first = if c.sourceLength then math.max(0, c.start - offset) else 0
        nextClip.start = math.clamp(c.start + delta, first, finish - 1)
        nextClip.length = finish - nextClip.start
        if c.sourceLength then nextClip.offset = offset + nextClip.start - c.start end
    else
        local limit = drag.frames - c.start
        if c.sourceLength then limit = math.min(limit, c.sourceLength - offset) end
        nextClip.length = math.clamp(c.length + delta, 1, limit)
    end
    local total = (c.fadeIn or 0) + (c.fadeOut or 0)
    if total > nextClip.length then
        local fade = math.round(nextClip.length * (c.fadeIn or 0) / total)
        nextClip.fadeIn, nextClip.fadeOut = fade, nextClip.length - fade
    end
    return nextClip
end

local function listener(props: ClipBlockProps, first: number, last: number): (ui.DragEvent) -> ()
    local c, change = props.clip, props.onClipChange
    local snap = props.snap or 1
    assert(snap > 0 and snap % 1 == 0, "expected a positive whole snap step")
    return function(event: ui.DragEvent): ()
        if not change then return end
        local key = event.gesture
        if event.phase == "start" then
            local frame = viewport.bounds(event.currentTarget)
            if not frame or frame.width <= 0 then return end
            local x = event.origin.x - frame.x
            local scale = (last - first) / frame.width
            local edge = math.min(6, c.length / scale / 3)
            -- An edge cropped by the viewport is not a trim handle.
            local edit = if first == c.start and x <= edge then "trimStart"
                elseif last == c.start + c.length and x >= frame.width - edge then "trimEnd"
                elseif event.modifiers.alt and c.sourceLength then "slip" else "move"
            drags[key] = {
                initial = table.clone(c), edit = edit, frames = props.frames, snap = snap,
                framesPerPixel = scale,
            }
        end
        local drag = drags[key]
        if not drag then return end
        local step = if event.modifiers.shift then 1 else drag.snap
        local dx = event.position.x - event.origin.x
        local delta = math.round(dx * drag.framesPerPixel / step) * step
        if event.phase == "cancel" or event.phase == "start" then delta = 0 end
        if event.phase == "cancel" or event.phase == "end" then drags[key] = nil end
        local value = if delta == 0 then table.clone(drag.initial) else proposal(drag, delta)
        change({ id = event.id, phase = event.phase, edit = drag.edit, clip = value })
    end
end

function clip.samples(props: EnvelopeProps): samples.Samples
    local view = props.interval or { start = 0, span = 1 }
    assert(view.start >= 0 and view.span > 0 and view.start + view.span <= 1, "invalid peak interval")
    return samples.slice(props.peaks, view, false)
end

function clip.waveform(envelope: Envelope, props: ClipWaveformProps): ui.Element
    local c = props.clip
    validate(c)
    local length = c.sourceLength or c.length
    return envelope({
        color = props.color, peaks = props.peaks, width = props.width, height = props.height, flex = props.flex,
        interval = { start = (c.offset or 0) / length, span = c.length / length },
    })
end

-- A row of weighted spaces keeps placement relative as the lane resizes.
-- Keep the target mounted at zero width if the active drag leaves the viewport.
function clip.block(face: Face, envelope: Envelope, props: ClipBlockProps): ui.Element
    local c, frames = props.clip, props.frames
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    validate(c)
    assert(c.start + c.length <= frames, "clip exceeds the timeline")
    local view = viewport.interval(props.interval)
    local left, span = view.start * frames, view.span * frames
    local right = left + span
    local first = math.clamp(c.start, left, right)
    local last = math.clamp(c.start + c.length, left, right)
    local length = last - first
    local preview: ui.Element? = nil
    if length > 0 and props.peaks then
        local source = c.sourceLength or c.length
        local start = ((c.offset or 0) + (first - c.start)) / source
        preview = envelope({
            color = props.color, peaks = props.peaks,
            interval = { start = start, span = math.min(length / source, 1 - start) },
        })
    end
    local editable = not props.locked and props.onClipChange ~= nil
    local body = face {
        id = props.id, text = props.text, color = props.color, selected = props.selected, preview = preview,
        fadeIn = if length > 0 then math.max(0, c.start + (c.fadeIn or 0) - first) / length else 0,
        fadeOut = if length > 0 then math.max(0, last - (c.start + c.length - (c.fadeOut or 0))) / length else 0,
        height = "full",
        width = if length == 0 then 0 else nil,
        flex = if length == 0 then "none" else length / span,
        onBounds = if editable then viewport.measure else nil,
        onDrag = if editable then listener(props, first, last) else nil,
        dragStart = "immediate",
    }
    local children = {}
    if first > left then table.insert(children, ui.column({}, { flex = (first - left) / span })) end
    table.insert(children, body)
    if last < right then table.insert(children, ui.column({}, { flex = (right - last) / span })) end
    return ui.row(children, { width = "full", height = "full" })
end

return table.freeze(clip)
