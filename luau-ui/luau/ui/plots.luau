local ui = require("@lib/ui")
local samples = require("./internal/samples")
local viewport = require("./internal/viewport")

export type ScopeProps = viewport.ViewportProps & { samples: {number} }
export type Channel = { values: {number}, color: number }
export type SpectrumProps = viewport.ViewportProps & {
    channels: {Channel},
    formatFrequency: ((fraction: number) -> string)?,
}
export type PlayheadProps = ui.Layout & viewport.Seek & { id: string }
export type WaveformProps = viewport.ViewportProps & viewport.Seek & { peaks: {number} }

type SpectrumLayer = { samples: samples.Samples, color: number }

type Native = {
    axisLabel: (string) -> ui.Element,
    scopeTrace: (samples.Samples, ui.Props) -> ui.Element,
    spectrumBars: ({SpectrumLayer}, ui.Props) -> ui.Element,
    waveformBars: (samples.Samples, number, ui.Props) -> ui.Element,
    seekTrack: (ui.ProgressProps) -> ui.Element,
    sparkbars: ({number}, ui.Props?) -> ui.Element,
    sparkline: ({number}, ui.Props?) -> ui.Element,
}

local native: Native = ...
local plots = {}

--[[ Fills the available area with normalized bars. Each pixel column keeps its highest sample. ]]
function plots.sparkbars(values: {number}, props: ui.Props?): ui.Element
    return native.sparkbars(values, props)
end

--[[ Draws a normalized trace in the available area. Non-finite samples leave gaps. ]]
function plots.sparkline(values: {number}, props: ui.Props?): ui.Element
    return native.sparkline(values, props)
end

--[[ Draws a seek line and tick at a normalized position. ]]
function plots.seekTrack(props: ui.ProgressProps): ui.Element
    return native.seekTrack(props)
end

--[[
    Press or drag to seek to an absolute fraction in 0–1. Escape restores the position
    before the press. Apply event.value and call ui.notify() to update the track.
]]
function plots.mediaPlayhead(props: PlayheadProps): ui.Element
    local listeners = viewport.controls(props, viewport.interval(nil), nil, props)
    return plots.seekTrack({
        id = props.id, value = props.value, width = props.width, height = props.height, flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY,
        onBounds = listeners.onBounds, onDrag = listeners.onDrag, dragStart = "immediate",
    })
end

--[[
    Draw a signed trace from samples in -1–1. To enable pointer-centered wheel zoom
    and horizontal drag panning, store event.interval in onIntervalChange, pass it back
    as interval, and call ui.notify(). The interval starts at { start = 0, span = 1 }.
    Enabling zoom consumes wheel events, including at the 1x and 64x limits.
]]
function plots.scope(props: ScopeProps): ui.Element
    local view = viewport.interval(props.interval)
    return native.scopeTrace(
        samples.slice(props.samples, view, true),
        viewport.controls(props, view, props.onIntervalChange, nil)
    )
end

--[[
    Overlay channels in order, each with normalized values and a 24-bit RGB color.
    Uses the same interval as plots.scope. Supply formatFrequency to label the visible
    range using fractions of the full frequency domain.
]]
function plots.spectrum(props: SpectrumProps): ui.Element
    local view = viewport.interval(props.interval)
    local channels: {SpectrumLayer} = {}
    for _, channel in props.channels do
        table.insert(channels, { samples = samples.slice(channel.values, view, false), color = channel.color })
    end
    local format = props.formatFrequency
    local plot: ui.Layout & { id: string } = if format then { id = props.id, flex = 1, height = "full" } else props
    local bars = native.spectrumBars(channels, viewport.controls(plot, view, props.onIntervalChange, nil))
    if not format then return bars end

    local function spacer(): ui.Element
        return ui.column({}, { flex = 1 })
    end
    local axis = ui.column({
        native.axisLabel("1.0"), spacer(), native.axisLabel("0.5"), spacer(), native.axisLabel("0.0"),
    }, { width = 44.8, height = "full", flex = "none" })
    return ui.column({
        ui.row({ axis, bars }, { flex = 1 }),
        ui.row({
            ui.column({}, { width = 44.8, flex = "none" }),
            native.axisLabel(format(view.start)), spacer(),
            native.axisLabel(format(view.start + view.span / 2)), spacer(),
            native.axisLabel(format(view.start + view.span)),
        }, { flex = "none" }),
    }, {
        width = props.width or "full", height = props.height or "full", flex = props.flex,
        overflowX = props.overflowX, overflowY = props.overflowY, id = props.id .. "/axes",
    })
end

--[[
    Draw normalized peak magnitudes and a playhead. Drag to seek in the full recording.
    Supply onIntervalChange for wheel zoom and Alt-drag panning as in plots.scope.
]]
function plots.waveform(props: WaveformProps): ui.Element
    local view = viewport.interval(props.interval)
    return native.waveformBars(samples.slice(props.peaks, view, false), math.clamp(props.value, 0, 1),
        viewport.controls(props, view, props.onIntervalChange, props))
end

return table.freeze(plots)
