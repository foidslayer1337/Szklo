# Source guide

**State and window**

- `main.rs` owns the Win32 window, the message loop and the pacing of animations. It turns damage into partial repaints.
- `app.rs` holds the state: navigation, selection, search, settings, keyboard, mouse and what every action does.
- `tabs.rs` stores navigation state for inactive tabs and draws the tab strip.

**Drawing**

- `paint.rs` is the software compositor: shapes, lenses, shadows, rims, pictures and cached text.
- `symbols.rs` contains the line icons as strokes. `art.rs` draws the coloured file icons.
- `glass.rs` contains the look: materials, sliders, accent colours and the settings sheet.
- `view.rs` lays out and draws the list, the grids, the bars, the sidebar and the dialogs.
- `menu.rs` draws the pop-up menus. `field.rs` is the text field.
- `peek.rs` loads and draws the preview pane and Quick Look.

**Files**

- `model.rs` scans directories, sorts, searches and calculates folder sizes.
- `ops.rs` runs file operations and undoes them. It also writes and reads archives.
- `clip.rs` handles clipboard formats.
- `shell.rs` talks to the Windows Shell: open, shortcuts, properties, terminal and the system context menu.
- `thumbs.rs` runs the helper process for thumbnails and Shell icons and keeps a bounded cache.
- `open_with.rs` lists Windows association handlers, draws the app chooser and launches the selected program.
- `drag.rs` routes OLE drag events to native Windows Shell drop targets. `preview.rs` draws the floating drag preview.

**Tests**

- `tests.rs` exercises file operations, archives, listings, settings, layout and repainting.
- `../tests/icons.rs` checks the protocol of the helper process.
- `SZKLO_FRAMES=<folder> cargo test frames` writes finished frames as raw BGRA files.
