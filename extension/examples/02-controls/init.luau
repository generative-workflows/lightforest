local ui = require("@extension/ui")

local function init(): ()
end

local function createView(): ui.View
    local gain = -12

    local function setGain(event: ui.ValueEvent): ()
        gain = event.value
        ui.notify()
    end

    local function build(): ui.Element
        return ui.column {
            ui.knob {
                id = "gain-knob",
                value = gain,
                min = -60,
                max = 12,
                diameter = 48,
                onValueChange = setGain,
            },
            ui.slider {
                id = "gain-slider",
                value = gain,
                min = -60,
                max = 12,
                readout = string.format("Gain %.1f dB", gain),
                onValueChange = setGain,
            },
        }
    end

    return { build = build }
end

return { init = init, createView = createView }
