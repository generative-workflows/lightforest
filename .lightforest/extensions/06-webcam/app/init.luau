local app = require("@app/runtime")
local ui = require("@app/ui")
local capture = require("@media/capture")
local task = require("@std/task")

local function create(view: ui.ViewHandle): ui.View
    local cameras: { capture.Camera } = {}
    local stream: capture.BufferedVideoStream? = nil
    local surface = ui.surface()
    local status = "Find cameras to start a preview"
    local running = false
    local job: Task? = nil

    local function stop(): ()
        if stream then
            stream:close()
        end
        if job then
            task.cancel(job)
        end
        stream, job = nil, nil
        surface = ui.surface()
        running = false
        status = "Stopped"
        view:notify()
    end

    local function preview(camera: capture.Camera): ()
        local source = camera:open():buffered(2)
        stream = source
        status = `{camera.name}  ·  {source.width} × {source.height}  ·  {source.fps} fps`
        view:notify()
        while true do
            surface:present(source:readLatest().image)
        end
    end

    local function start(camera: capture.Camera?): ()
        if running then
            return
        end
        running = true
        status = if camera then "Starting camera…" else "Looking for cameras…"
        view:notify()
        job = task.spawn(function()
            local ok, message = pcall(function()
                if camera then
                    preview(camera)
                else
                    cameras = capture.cameras()
                    status = if #cameras == 0
                        then "No cameras found"
                        else "Choose a camera to preview"
                end
            end)
            if stream then
                stream:close()
            end
            stream = nil
            running = false
            if not ok then
                status = tostring(message)
            end
            view:notify()
        end)
    end

    local function build(): ui.Element
        local controls = {}
        if running then
            table.insert(controls, ui.button { id = "stop", text = "Stop", onClick = stop })
        else
            table.insert(
                controls,
                ui.button {
                    id = "scan",
                    text = "Find cameras",
                    onClick = function()
                        start(nil)
                    end,
                }
            )
            for index, camera in cameras do
                table.insert(
                    controls,
                    ui.button {
                        id = `camera-{index}`,
                        text = camera.name,
                        onClick = function()
                            start(camera)
                        end,
                    }
                )
            end
        end
        local picture = if stream
            then ui.image(
                surface,
                { id = "preview", flex = 1, width = "full", overflowY = "hidden" }
            )
            else ui.column({}, { flex = 1 })
        return ui.column({
            picture,
            ui.caption(status),
            ui.row(controls, { id = "toolbar", height = 36, flex = "none", overflowX = "scroll" }),
        }, { width = "full", height = "full" })
    end

    return { build = build, dispose = stop }
end

local function init(): ()
    app.registerView {
        id = "webcam",
        name = "Webcam",
        description = "Choose a camera and preview live frames.",
        create = create,
    }
end

return { init = init }
