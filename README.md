# Lightforest

Run the desktop app with `cargo run`. On Linux, GPUI's X11 backend requires
the XKB Common X11 development library (`libxkbcommon-x11-dev` on Debian
and Ubuntu).

Drag a tab into the other panel to group them, or toward an edge to split
them. The left sidebar stays pinned. Restarting restores the initial layout.

The executable calls `lightforest::run()` in `src/lib.rs`. The workspace
assembles the layout in `src/workspace.rs`. Individual views live in
`src/regions/`.
