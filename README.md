# Lightforest

Keep checkouts of `lightforest-runtime` and `lightforest-ui` beside this
repository. Cargo uses both as local path dependencies.

Run the desktop app with `cargo run`. Drag the divider to resize both regions.
Drag the top grip onto the other region to swap, or near its edge to split.
Hold Alt (Option on macOS) and Shift while dragging inside a region to detach
and resize it. Drag its grip to move it. Escape cancels a drag.

## Try an extension

Run `cargo run` from this repository's root. Open **Extensions** in the left
rail and choose **Load** on Counter. Choose **Open** beside the Counter view,
then focus the other region and open Summary. Click the counter to update
both views. You can also open two independent counters.

**Close** clears the focused view and keeps the app running. Opening a new
view replaces the focused view once its first build succeeds. **Unload**
stops the app and clears all of its views.

Edit `.lightforest/extensions/01-counter/app/init.luau` and choose **Reload**
or press **Ctrl+R** with that region focused. Lightforest rereads the manifest
and starts a fresh instance. It reopens every mounted view by ID. If any
view is missing or fails to build, the drawer displays the error and the
old instance keeps all its views.

## Add an extension

Create a directory under either of these locations.

- Project — `.lightforest/extensions/` under the working directory at launch.
- Global — `lightforest/extensions/` under the user's local data directory
  (for example, `~/.local/share/lightforest/extensions/` on Linux by default).

Put an `extension.toml` in the new directory.

```toml
name = "Counter"

[app]
path = "app"
```

The path points to a directory inside the extension containing `init.luau`.
An extension with only assets can omit `[app]`. The name defaults to the
directory name. Extensions can share a name, even in the same scope.

Lightforest scans immediate children at startup and when you choose **Scan**.
Scanning never executes code. If you remove a running extension's directory,
you can still use its current view until you unload or replace it.

## Register views

Export `init()` from `app/init.luau`. Register zero or more factories during
initialization. Each ID must be unique within the app. The drawer lists
views in registration order. The description and icon are optional.

```luau
local app = require("@app/runtime")
local icons = require("@app/icons")
local time = require("@app/time")
local ui = require("@app/ui")

local function createClock(view: ui.ViewHandle): ui.View
    local start = time.now()
    local elapsed = 0
    local stop = time.onFrame(function(now)
        local seconds = math.floor(now - start)
        if seconds ~= elapsed then
            elapsed = seconds
            view:notify()
        end
    end)
    return {
        build = function() return ui.label(tostring(elapsed)) end,
        dispose = stop,
    }
end

local function init(): ()
    app.registerView {
        id = "clock",
        name = "Clock",
        description = "Seconds since opening this view",
        icon = icons.tabler.play,
        create = createClock,
    }
end

return { init = init }
```

Each opening calls the factory with a fresh handle. Keep shared state at
module scope and per-view state inside the factory.

| Call | Views that rebuild |
| --- | --- |
| `ui.notify()` | The mount handling the current UI event |
| `view:notify()` | One mount, from any callback. A closed handle does nothing |
| `registration:notify()` | All open mounts of the view returned by `app.registerView` |

The worker processes callbacks serially. If GPUI still has a tree to render,
further notifications for that mount produce one rebuild with the latest state
after GPUI consumes the tree. Other mounts can continue independently.

## Compose a view

Start with `@app/ui` for text, buttons, icons, layout, input, measurement and
scroll handles. Import specialized controls from their families. Each family
returns ordinary `ui.Element` values, so a custom control can be a Luau function.

```luau
local ui = require("@app/ui")
local controls = require("@app/ui/controls")

local function createGain(_view: ui.ViewHandle): ui.View
    local gain = 0.5
    local function change(event: ui.ValueEvent): ()
        gain = event.value
        ui.notify()
    end
    return {
        build = function()
            return ui.row {
                ui.label("Gain"),
                controls.knob { id = "gain", value = gain, onValueChange = change },
            }
        end,
    }
end
```

### Migrating from the flat UI module

| Import | Constructors moved from `ui` |
| --- | --- |
| `@app/ui/controls` | `dial`, `labeledDial`, `sliderTrack`, `knob`, `labeledKnob`, `slider` |
| `@app/ui/navigation` | `navigationItem`, `navigationSection`, `navigationMessage`, `navigationStatus` and `navigationFooter` become `item`, `section`, `message`, `status` and `footer`. Also `chevronBranch`, `controlGroup`, `controlTabs` and `choiceTabs` |
| `@app/ui/scroll` | `scrollbar` becomes `bar`. Create the handle with `ui.scrollHandle()` |
| `@app/ui/plots` | `sparkbars`, `sparkline`, `scope`, `spectrum`, `waveform`, `seekTrack`, `mediaPlayhead` |
| `@app/ui/timeline` | Ruler, tracks, clips, keys, ranges and playback. `timelineRuler` becomes `ruler`, `timelinePlayhead` becomes `playhead` and the bare `playhead` becomes `playheadLine` |

Import specialized types from the same module as the constructor, for example
`controls.KnobProps` and `timeline.Clip`. Shared types such as `ui.ValueEvent`,
`ui.Interval` and `ui.DragEvent` stay in `ui`.

Keep application values in the view. An element handle is valid for one build.
Use `event.currentTarget` as a weak table key for state that should survive
while the same ID remains mounted. Use `event.gesture` for one drag.

## Schedule work

`time.now()` returns fractional seconds from a monotonic clock starting at
app startup. `time.after(seconds, callback)` runs once after at least that
delay, even with no views open. `time.onFrame(callback)` subscribes to GPUI
frames and receives timestamps on the same clock. All callbacks for a frame
share its timestamp. A busy worker skips missed frames.

Both functions return a cancellation function. Calling it repeatedly or
from the callback itself is safe. Subscriptions belong to the app. Use a
view's optional `dispose` callback to cancel work on close or a failed first
build. Unloading or replacing the entire app stops the VM and all of its work
without waiting for individual cleanup callbacks.

## Workspace

- `app/` owns the GPUI main thread, regions, extension registries, and activation.
- `extension/` reads and validates extension manifests.
- `app-host/` shares a runtime across instances and starts one thread per
  application script. Dropping an instance requests shutdown.
- `luau-ui/` owns the typed Luau wrappers, VM-local callbacks, transferable
  trees, and GPUI views. It can be registered independently of the app.

Each view has a `build()` function returning a fresh tree. Use `ui.column(children)` or
`ui.grid { columns = 2, children = children }` to arrange text and buttons.
Children are a dense array of elements from the current build. Each element
can appear once in a tree, up to 256 levels deep including the root.
Filesystem, network, and process access
remain disabled by default.

### Embedding the UI library

Register `lightforest_luau_ui::library()` under the host's chosen namespace.
Wrap the runtime instance once with `lightforest_luau_ui::Instance::new`.
This replaces the separate `Views` collection. Call `attach(view, connection)`,
`dispatch(event)` and `notify(id)` on that instance in worker order. It also
forwards `exports`, `call`, `run_until` and `interrupt_handle`. The app host
adds registration and timers independently.

Run `cargo test --workspace` for the Rust and embedded Luau tests.

## Benchmark Luau tree construction

Run `cargo bench -p lightforest-luau-ui --bench build` from the workspace root.
Criterion measures a text column, a grid of buttons with individual closures,
and a grid of columns containing text and a button. Each tree has 100, 1,000,
or 10,000 elements including containers.

The benchmark reuses one VM per workload and size. Each iteration dispatches
the previous view's close event, if present, and calls `Instance::attach` with
an existing Luau view. This includes building and validating the tree, publishing
it to an in-process channel, and retaining and releasing callbacks. VM startup
and shutdown, GPUI entity setup and receiver cleanup are outside the timer.
The benchmark runs on one thread with drawing disabled.

To compare implementation changes, keep the workloads fixed and run these
commands before and after editing the implementation.

```sh
cargo bench -p lightforest-luau-ui --bench build -- --save-baseline before
cargo bench -p lightforest-luau-ui --bench build -- --baseline before
```
