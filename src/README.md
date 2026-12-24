# Source guide

- `main.rs` owns the Win32 message loop, keyboard handling, preferences and rendering orchestration.
- `tabs.rs` stores navigation state for inactive tabs and draws the tab strip.
- `drag.rs` routes OLE drag events to native Windows Shell drop targets.
- `open_with.rs` lists Windows association handlers, draws the app chooser and launches the selected program.
- `clip.rs` handles clipboard formats and file operations for paste.
- `model.rs` scans directories, groups Downloads by day and calculates folder sizes.
- `paint.rs` manages the GDI back buffer, row reuse and alpha compositing.
- `glass.rs` contains the appearance and language controls.
- `tests.rs` exercises file operations, rendering, tabs and shell integration.
- `icons.rs` runs the optional Shell icon helper and maintains a bounded in-memory cache.
- `preview.rs` draws a floating preview and handles OLE drag feedback.
- `art.rs` generates three premultiplied BGRA icon sheets at build time.
- `builtin.rs` maps file extensions to icons and draws the embedded sheets.
