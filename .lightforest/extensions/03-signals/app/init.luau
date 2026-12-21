local app = require("@app/runtime")
local ui = require("@app/ui")

local profiles = {
    { id = "pure", text = "Sine" },
    { id = "odd", text = "Odd" },
    { id = "all", text = "All harmonics" },
}
local displays = {
    { id = "wave", text = "Waveform" },
    { id = "scope", text = "Scope" },
    { id = "spectrum", text = "Spectrum" },
}

-- A short synthetic note. The spectrum shows its unwindowed harmonics.
local function note(profile: string, cycles: number, gain: number): ({number}, {number}, {number})
    local samples = table.create(2049, 0)
    local peaks = table.create(512, 0)
    local bins = table.create(512, 0)
    local last = if profile == "pure" then 1 else 8
    for harmonic = 1, last, if profile == "odd" then 2 else 1 do
        local frequency = cycles * harmonic
        local level = gain / harmonic
        bins[frequency + 1] = level
        for i = 0, 2048 do
            samples[i + 1] += level * math.sin(2 * math.pi * frequency * i / 2048)
        end
    end
    for i = 0, 2048 do
        local t = i / 2048
        local sample = samples[i + 1] * math.sin(math.pi * t)
        samples[i + 1] = sample
        local bin = math.min(512, 1 + math.floor(i / 4))
        peaks[bin] = math.max(peaks[bin], math.abs(sample))
    end
    return samples, peaks, bins
end

local function createSignals(_view: ui.ViewHandle): ui.View
    local scroll = ui.scrollHandle()
    local profile, display = "odd", "wave"
    local controlsOpen, notesOpen = true, true
    local height, gain, cycles, position = 240, 0.65, 12, 0.3
    local samples, peaks, bins = note(profile, cycles, gain)
    local time: ui.Interval = { start = 0, span = 1 }
    local frequency: ui.Interval = { start = 0, span = 1 }

    local function updateNote(): ()
        samples, peaks, bins = note(profile, cycles, gain)
        ui.notify()
    end

    local function seek(e: ui.ValueEvent): ()
        position = e.value
        ui.notify()
    end

    local function navigate(e: ui.IntervalEvent): ()
        if display == "spectrum" then frequency = e.interval else time = e.interval end
        ui.notify()
    end

    local function plot(): ui.Element
        if display == "spectrum" then
            return ui.spectrum {
                id = "spectrum", flex = 1, channels = { { values = bins, color = 0x2dd4bf } },
                interval = frequency, onIntervalChange = navigate,
                formatFrequency = function(x) return string.format("%.1f Hz", x * #bins) end,
            }
        elseif display == "scope" then
            return ui.scope {
                id = "scope", flex = 1, samples = samples, interval = time, onIntervalChange = navigate,
            }
        end
        return ui.waveform {
            id = "wave", flex = 1, peaks = peaks, value = position, onValueChange = seek,
            interval = time, onIntervalChange = navigate,
        }
    end

    local function settings(): {ui.Element}
        return {
            ui.controlTabs {
                id = "profile", items = profiles, selected = profile,
                onSelect = function(key) profile = key; updateNote() end,
            },
            ui.slider {
                id = "gain", value = gain, readout = string.format("Gain %.0f%%", gain * 100),
                onValueChange = function(e) gain = e.value; updateNote() end,
            },
        }
    end

    local function notes(): {ui.Element}
        local rows = {}
        for i = 1, 48 do
            table.insert(rows, ui.navigationItem {
                id = `note-{i}`, text = `{i} Hz`, selected = cycles == i,
                onClick = function() cycles = i; updateNote() end,
            })
        end
        return rows
    end

    local function build(): ui.Element
        local preview = ui.column({
            ui.choiceTabs {
                id = "display", items = displays, selected = display,
                onSelect = function(key) display = key; ui.notify() end,
            },
            plot(),
            ui.mediaPlayhead { id = "seek", value = position, onValueChange = seek },
        }, { height = "full" })
        return ui.navigationFooter {
            id = "library", scrollHandle = scroll, footer = preview, footerHeight = height,
            onHeightChange = function(e) height = e.value; ui.notify() end,
            children = {
                ui.controlGroup {
                    id = "controls", title = "Signal", expanded = controlsOpen, children = settings,
                    onToggle = function(open) controlsOpen = open; ui.notify() end,
                },
                ui.navigationSection {
                    title = "One-second notes",
                    children = { ui.chevronBranch {
                        id = "notes", title = "Frequency", expanded = notesOpen, children = notes,
                        onToggle = function(open) notesOpen = open; ui.notify() end,
                    } },
                },
            },
        }
    end
    return { build = build }
end

local function init(): ()
    app.registerView { id = "signals", name = "Signals", create = createSignals }
end

return { init = init }
