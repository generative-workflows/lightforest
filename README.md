# Lightforest

Keep a checkout of `lightforest-runtime` beside this repository. Cargo uses
`../lightforest-runtime/runtime` directly. On Linux, GPUI's X11 backend
requires the XKB Common X11 development library (`libxkbcommon-x11-dev` on Debian
and Ubuntu).

Run the desktop app with `cargo run`. Drag a tab into the other panel to group
them, or toward an edge to split them. The left sidebar stays pinned.
Restarting restores the initial layout.

## Try an extension

From the workspace root, run

```sh
LIGHTFOREST_EXTENSION=extension/examples/01-counter cargo run
```

The two tabs share one Luau VM. Each call to `createView()` allocates a private
counter. Click a button to increment it, or use the tab menu to close a view.

Edit `extension/examples/01-counter/init.luau` and press **Ctrl+R** to start a
fresh instance. A load or initialization error leaves the current extension
running. Once startup succeeds and the app queues the new views, it drops the
previous extension. The first builds happen asynchronously. A failed first
build leaves that region empty and logs the error to stderr.

## Workspace

- `app/` owns the GPUI main thread, dock layout, and running extensions.
  The example uses the source directory as the extension identity.
- `extension/` shares a runtime across instances and starts one thread per
  instance. Dropping an extension requests shutdown. Its views can outlive it.
- `luau-ui/` owns the typed Luau wrappers, VM-local callbacks, transferable
  trees, and GPUI views. It can be registered independently of the app.

An extension exports `init()` and `createView()`. Each view has a `build()`
function returning a fresh `ui.text` or `ui.button` element. Call `ui.notify()`
in a click callback to rebuild that view after the callback returns. The
worker processes events serially. The `@extension/app` module is an empty stub.

Run `cargo test --workspace` for the Rust and embedded Luau tests.
