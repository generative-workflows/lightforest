local ui = require("@lib/ui")
local samples = require("./internal/samples")
local tabs = require("./internal/tabs")
local viewport = require("./internal/viewport")
local clip = require("./timeline/clip")
local keys = require("./timeline/keys")
local playback = require("./timeline/playback")

export type TrackHeadingProps = ui.Props & clip.Heading
export type ClipFaceProps = clip.ClipFaceProps
export type EnvelopeProps = clip.EnvelopeProps
export type Clip = clip.Clip
export type ClipEvent = clip.ClipEvent
export type ClipItem = clip.ClipItem
export type ClipBlockProps = clip.ClipBlockProps
export type ClipWaveformProps = clip.ClipWaveformProps
export type KeyCurveProps = keys.KeyCurveProps
export type Key = keys.Key
export type KeyEvent = keys.KeyEvent
export type KeyLaneProps = keys.KeyLaneProps
export type RangeTrackProps = playback.RangeTrackProps
export type PlaybackRange = playback.PlaybackRange
export type RangeEvent = playback.RangeEvent
export type PlaybackRangeProps = playback.PlaybackRangeProps
export type TimecodeProps = playback.TimecodeProps
export type PlaybackAction = playback.PlaybackAction
export type PlaybackControlsProps = playback.PlaybackControlsProps
export type PlaybackModeProps = playback.PlaybackModeProps
export type RulerUnitsProps = playback.RulerUnitsProps
export type InOutReadoutProps = playback.InOutReadoutProps
export type TimeScaleProps = ui.Props & { labels: {string} }
export type TrackGridProps = ui.Props & { divisions: number, content: ui.Element? }
export type LineProps = ui.ProgressProps & { cap: boolean? }
export type RulerProps = viewport.ViewportProps & viewport.Seek & {
    frames: number, frameRate: number?, divisions: number?,
}
export type PlayheadProps = ui.Layout & { interval: ui.Interval?, value: number, cap: boolean? }
export type TrackHeaderProps = ui.Dimensions & clip.Heading & {
    id: string, onSelect: (id: string) -> (),
    muted: boolean?, onMuteChange: ((muted: boolean) -> ())?,
}
export type TrackLaneProps = ui.Dimensions & clip.Editing & {
    id: string, onIntervalChange: ((event: ui.IntervalEvent) -> ())?,
    clips: {ClipItem}?, divisions: number?, value: number?, children: {ui.Element}?,
}

type Layer = ui.Element | ui.Positioned

type Native = {
    timeScale: (TimeScaleProps) -> ui.Element,
    trackGrid: (TrackGridProps) -> ui.Element,
    playhead: (LineProps) -> ui.Element,
    trackHeading: (TrackHeadingProps) -> ui.Element,
    clipFace: (ClipFaceProps) -> ui.Element,
    peakEnvelope: (samples.Samples, EnvelopeProps) -> ui.Element,
    keyCurve: (KeyCurveProps) -> ui.Element,
    rangeTrack: (RangeTrackProps) -> ui.Element,
    timeReadout: (string, ui.Props?) -> ui.Element,
    transportButton: (ui.Icon, boolean, ui.Props) -> ui.Element,
    inOutReadout: (string, string, ui.Props) -> ui.Element,
    choiceTab: tabs.Header,
    choiceSegment: tabs.Header,
}

local native: Native = ...
local timeline = {}

--[[ Draw equally spaced labels with quarter ticks. ]]
function timeline.timeScale(props: TimeScaleProps): ui.Element
    return native.timeScale(props)
end

--[[ Draw the same quarter ticks as timeline.timeScale behind optional lane content. ]]
function timeline.trackGrid(props: TrackGridProps): ui.Element
    return native.trackGrid(props)
end

--[[ Draw a vertical line at a normalized position with an optional cap. ]]
function timeline.playheadLine(props: LineProps): ui.Element
    return native.playhead(props)
end

--[[ Draw a track title with a 24-bit color stripe and optional selection. ]]
function timeline.trackHeading(props: TrackHeadingProps): ui.Element
    return native.trackHeading(props)
end

--[[ Draw a caption and optional preview beneath the selection outline and normalized fades. ]]
function timeline.clipFace(props: ClipFaceProps): ui.Element
    return native.clipFace(props)
end

--[[ Draw centered peak magnitudes in a normalized source interval. ]]
function timeline.peakEnvelope(props: EnvelopeProps): ui.Element
    return native.peakEnvelope(clip.samples(props), props)
end

--[[ Connect the supplied normalized points in order. Y increases upwards. ]]
function timeline.keyCurve(props: KeyCurveProps): ui.Element
    return native.keyCurve(props)
end

--[[ Draw brackets at normalized start and finish positions. ]]
function timeline.rangeTrack(props: RangeTrackProps): ui.Element
    return native.rangeTrack(props)
end

--[[ Display a formatted time string. ]]
function timeline.timeReadout(text: string, props: ui.Props?): ui.Element
    return native.timeReadout(text, props)
end

--[[
    Position a clip in a full lane. Start, length, offset, sourceLength, fades and
    snap are in whole frames. With onClipChange, drag the body to move or the
    edges to trim. Alt-drag slips a source, Shift bypasses snap. Escape restores
    the initial clip. Store event.clip and call ui.notify() for live previews.
]]
function timeline.clipBlock(props: ClipBlockProps): ui.Element
    return clip.block(timeline.clipFace, timeline.peakEnvelope, props)
end

--[[ Crop supplied peaks to the clip's source offset and length. ]]
function timeline.clipWaveform(props: ClipWaveformProps): ui.Element
    return clip.waveform(timeline.peakEnvelope, props)
end

--[[ Drag keys in time and value. Supply strictly increasing whole frames and values in 0–1. ]]
function timeline.keyLane(props: KeyLaneProps): ui.Element
    return keys.lane(timeline.keyCurve, props)
end

--[[ Sample ordered keys with linear interpolation or hold. An empty lane returns nil. ]]
function timeline.keyValueAt(points: {Key}, frame: number, hold: boolean?): number?
    return keys.valueAt(points, frame, hold)
end

local function divisions(count: number?): number
    local n = count or 8
    assert(n % 1 == 0 and n >= 1 and n <= 256, "expected 1 to 256 divisions")
    return n
end

--[[ Project a position in 0–1 into the visible interval. Hide it outside the view. ]]
function timeline.playhead(props: PlayheadProps): ui.Element
    local view = viewport.interval(props.interval)
    assert(math.abs(props.value) < math.huge, "expected a finite playhead")
    local x = (props.value - view.start) / view.span
    if x < 0 or x > 1 then
        return ui.column({}, { width = props.width or "full", height = props.height or "full", flex = props.flex })
    end
    return timeline.playheadLine {
        value = x, cap = props.cap, width = props.width, height = props.height, flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY,
    }
end

--[[
    Seek in 0–1 across the full duration. Supply frameRate for seconds and frames.
    With onIntervalChange, wheel to zoom at the pointer, scroll sideways or
    Alt-drag to pan. Store the interval in the view and share it with the lanes.
]]
function timeline.ruler(props: RulerProps): ui.Element
    local view = viewport.interval(props.interval)
    local count, frames = divisions(props.divisions), props.frames
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local labels = {}
    for i = 0, count - 1 do
        local frame = math.round((view.start + view.span * i / count) * frames)
        table.insert(labels, playback.formatFrame(frame, props.frameRate, false))
    end
    local listeners = viewport.controls(props, view, props.onIntervalChange, props, true)
    return ui.stack({
        timeline.timeScale { labels = labels, height = "full" },
        timeline.playhead({ value = props.value, interval = view, cap = true }),
    }, {
        id = props.id, height = props.height or 32, width = props.width or "full", flex = props.flex or "none",
        overflowX = props.overflowX, overflowY = props.overflowY,
        onBounds = listeners.onBounds, onWheel = listeners.onWheel, onDrag = listeners.onDrag,
        dragStart = "immediate",
    })
end

--[[ Select a track by ID. An optional mute action has its own click target. ]]
function timeline.trackHeader(props: TrackHeaderProps): ui.Element
    local select, mute = props.onSelect, props.onMuteChange
    assert(type(select) == "function", "expected an onSelect function")
    local children = {
        timeline.trackHeading {
            id = props.id, text = props.text, selected = props.selected, color = props.color,
            flex = 1, onClick = function(id) select(id) end,
        },
    }
    if mute then
        local muted = props.muted == true
        table.insert(children, native.choiceTab("M", muted, {
            id = props.id .. "/mute", flex = "none", height = "full",
            onClick = function() mute(not muted) end,
        }))
    end
    return ui.row(children, {
        width = props.width, height = props.height or "full", flex = props.flex or "none",
    })
end

--[[
    Stack clips, optional children and a playhead on a grid. Match the ruler's
    frames, divisions and interval. Give every clip a stable view-wide ID.
    Use both overflowX and overflowY = "scroll" on a fixed-width parent so
    GPUI keeps horizontal panning separate from vertical scrolling.
]]
function timeline.trackLane(props: TrackLaneProps): ui.Element
    local view = viewport.interval(props.interval)
    local frames = props.frames
    assert(frames > 0 and frames % 1 == 0, "expected a positive whole frame count")
    local content: {Layer} = {}
    for _, item in props.clips or {} do
        local block = timeline.clipBlock({
            id = item.id, text = item.text, color = item.color, selected = item.selected,
            clip = item.clip, peaks = item.peaks, locked = item.locked,
            frames = frames, interval = view, snap = props.snap, onClipChange = props.onClipChange,
        })
        table.insert(content, { child = block, insets = { left = 0, top = 2, right = 0, bottom = 2 } })
    end
    for _, child in props.children or {} do table.insert(content, child) end
    local grid = timeline.trackGrid {
        divisions = divisions(props.divisions),
        content = if #content > 0 then ui.stack(content, {width = "full", height = "full"}) else nil,
    }
    local layers: {Layer} = { grid }
    if props.value ~= nil then
        table.insert(layers, timeline.playhead({ value = props.value, interval = view }))
    end
    local change = props.onIntervalChange
    local function wheel(event: ui.WheelEvent): ()
        local frame = viewport.bounds(event.currentTarget)
        if frame and frame.width > 0 and change then viewport.panWheel(event, frame.width, view, change) end
    end
    -- Leave vertical wheel events to the enclosing native scroll container.
    return ui.stack(layers, {
        id = props.id, width = props.width or "full", height = props.height or 56, flex = props.flex or "none",
        overflowX = "clip", overflowY = "clip",
        onWheel = if change then wheel else nil, onBounds = if change then viewport.measure else nil,
    })
end

--[[ Drag either end of a frame range. Start is inclusive and finish is exclusive. ]]
function timeline.playbackRange(props: PlaybackRangeProps): ui.Element
    return playback.range(timeline.rangeTrack, props)
end

--[[ Scrub a normalized position by one frame per pixel. Supply frameRate for HH:MM:SS:FF. ]]
function timeline.timecode(props: TimecodeProps): ui.Element
    return playback.clock(timeline.timeReadout, props)
end

--[[ Send first, previous, toggle, next or last actions. The caller owns playback. ]]
function timeline.playbackControls(props: PlaybackControlsProps): ui.Element
    return playback.controls(native.transportButton, props)
end

local function segments(props: tabs.TabsProps): ui.Element
    return ui.column({ tabs(native.choiceSegment, props, 1) }, {
        width = props.width, height = props.height or 32, flex = props.flex or "none",
    })
end

--[[ Choose between playing once and looping. ]]
function timeline.playbackMode(props: PlaybackModeProps): ui.Element
    return segments {
        id = props.id, width = props.width or 102, height = props.height, flex = props.flex,
        items = { { id = "loop", text = "Loop" }, { id = "once", text = "Once" } },
        selected = if props.loop then "loop" else "once",
        onSelect = function(key) props.onChange(key == "loop") end,
    }
end

--[[ Choose between frame labels and seconds with a frame remainder. ]]
function timeline.rulerUnits(props: RulerUnitsProps): ui.Element
    return segments {
        id = props.id, width = props.width or 148, height = props.height, flex = props.flex,
        items = { { id = "seconds", text = "Seconds" }, { id = "frames", text = "Frames" } },
        selected = if props.seconds then "seconds" else "frames",
        onSelect = function(key) props.onChange(key == "seconds") end,
    }
end

--[[ Display both playback boundaries in frames or seconds with a frame remainder. ]]
function timeline.inOutReadout(props: InOutReadoutProps): ui.Element
    return playback.readout(native.inOutReadout, props)
end

return table.freeze(timeline)
