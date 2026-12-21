local app = require("@app/runtime")
local ui = require("@app/ui")
local controls = require("@app/ui/controls")

local function createControls(_view: ui.ViewHandle): ui.View
    local gain = -12

    local function setGain(event: ui.ValueEvent): ()
        gain = event.value
        ui.notify()
    end

    local function build(): ui.Element
        return ui.column {
            controls.knob {
                id = "gain-knob",
                value = gain,
                min = -60,
                max = 12,
                diameter = 48,
                onValueChange = setGain,
            },
            controls.slider {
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

local function init(): ()
    app.registerView { id = "controls", name = "Controls", create = createControls }
end

return { init = init }
