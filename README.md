# Lightforest

Keep checkouts of `lightforest-runtime` and `lightforest-ui` beside this
repository. Cargo uses both as local path dependencies.

Run the desktop app with `cargo run`. Drag the divider to resize both regions.
Drag the top grip onto the other region to swap, or near its edge to split.
Hold Alt (Option on macOS) and Shift while dragging inside a region to detach
and resize it. Drag its grip to move it. Escape cancels a drag.

## Try an extension

Run `cargo run` from this repository's root. Open **Extensions** in the left
rail and choose **Load** on Counter. The app opens in the focused region.
Focus the other region to load Controls or Signals alongside it.
Loading another app into an occupied region replaces its current app after
the new view builds successfully.

Edit `.lightforest/extensions/01-counter/app/init.luau` and choose **Reload**
or press **Ctrl+R** with that region focused. Lightforest rereads the manifest
and starts a fresh instance. The old view stays interactive until the new
instance initializes and builds its first view. If either step fails, the
drawer displays the error and the old view keeps running. **Unload** stops
the instance and clears the region.

## Add an extension

Create a directory under either of these locations.

- Workspace — `.lightforest/extensions/` under the working directory at launch.
- Global — `lightforest/extensions/` under the user's OS data directory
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

## Workspace

- `app/` owns the GPUI main thread, regions, extension registries, and activation.
- `extension/` reads and validates extension manifests.
- `app-host/` shares a runtime across instances and starts one thread per
  application script. Dropping an instance requests shutdown.
- `luau-ui/` owns the typed Luau wrappers, VM-local callbacks, transferable
  trees, and GPUI views. It can be registered independently of the app.

A Luau app imports `@app/ui` and `@app/icons` as needed and exports `init()`
and `createView()`. Each view has a `build()`
function returning a fresh tree. Use `ui.column(children)` or
`ui.grid { columns = 2, children = children }` to arrange text and buttons.
Children are a dense array of elements from the current build. Each element
can appear once in a tree, up to 256 levels deep including the root. Call `ui.notify()`
in a click callback to rebuild that view after the callback returns. The
worker processes events serially. Filesystem, network, and process access
remain disabled by default.

Run `cargo test --workspace` for the Rust and embedded Luau tests.

## Benchmark Luau tree construction

Run `cargo bench -p lightforest-luau-ui --bench build` from the workspace root.
Criterion measures a text column, a grid of buttons with individual closures,
and a grid of columns containing text and a button. Each tree has 100, 1,000,
or 10,000 elements including containers.

The measured operation attaches an existing Luau view through `Views::attach`
and drops the VM-side view collection. It includes building and validating the
tree, publishing it to an in-process channel, and retaining and releasing the
callbacks. VM startup, GPUI entity setup, and receiver cleanup are outside the
timer. The benchmark runs on one thread with drawing disabled.

To compare implementation changes, keep the workloads fixed and run these
commands before and after editing the implementation.

```sh
cargo bench -p lightforest-luau-ui --bench build -- --save-baseline before
cargo bench -p lightforest-luau-ui --bench build -- --baseline before
```
