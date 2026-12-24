# Szkło

A lightweight, bilingual file manager for Windows 11 x64, built in Rust with Win32, GDI and the Windows desktop compositor.

## Getting started

Run **Szklo.exe** from this repository or build it from source. Pass a folder as the first argument to open it directly, for example `Szklo.exe "D:\Pictures"`. Szkło runs as a standalone application and leaves your default Windows shell and Windhawk settings unchanged.

Open **Wygląd** (Appearance) at the bottom of the sidebar or press **Ctrl+,**. Choose **English** or **Polski**. The language changes immediately. Windows dialogs, file names, and system error messages may follow the system language.

## Tabs and file transfers

- Click **+** to open This PC. Middle-click a folder, a drive or a pinned location to open it in a new tab. The context menu also offers **Open in new tab** for folders.
- Each tab keeps its own history, filter, sort order, selection and scroll position. Inactive tabs release their directory listings. Returning to a tab loads its current contents.
- Drag one or more files onto a folder, a pinned location, the Up arrow, a tab showing a folder, or empty space in the current folder. Drop directly on the tab to transfer to its folder. This PC itself is not a storage destination.
- Drag files to or from the Windows desktop and other compatible applications. Windows Shell handles the transfer, conflicts and progress. Hold **Ctrl** to request a copy or **Shift** to request a move. Check the cursor before releasing the mouse. Press **Esc** to cancel a drag.

## Browsing

Pin a selected folder or clear the selection to pin the current location. Right-click a pin to remove it. Downloads groups entries by the local day of their last modification. Click a column header to sort. Search filters names in the current folder.

Use the sidebar to toggle hidden files and folder sizes. Size calculation runs in the background and skips nested reparse points. Results can be incomplete for inaccessible or cloud-backed directories. Sorting by size uses file sizes and keeps folders grouped separately. The custom properties panel can calculate a folder size on demand.

## Appearance

Liquid Glass combines Windows Acrylic with translucent panels and rounded borders. Acrylic uses simpler edges. Mica picks up the desktop wallpaper. Solid disables transparency. The sliders adjust dimming and shine. Windows controls the blur radius and may disable transparency in some configurations.

Settings and pins are stored in `%LOCALAPPDATA%\Szklo\ustawienia.txt`. Existing settings from version 0.2 are supported.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+T / Ctrl+W | Open a tab / close the active tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 through Ctrl+8 / Ctrl+9 | Select a numbered tab / the last tab |
| Middle-click a tab | Close it |
| Ctrl+L / Ctrl+F | Edit the path / filter the folder |
| Alt+Left / Right / Up | Back / forward / parent folder |
| Ctrl+click / Shift+click | Toggle selection / select a range |
| Ctrl+A | Select all matching items |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy / cut / paste |
| Ctrl+Shift+C | Copy paths |
| Ctrl+Shift+N | Create a folder |
| F2 / Delete | Rename / request a move to the Recycle Bin |
| Alt+Enter | Show properties |
| Ctrl+H / F5 | Toggle hidden items / refresh |
| Ctrl+, | Appearance and language |

## Implementation notes

The application draws visible rows into a reusable bitmap. Scrolling reuses existing rows and repaints exposed or highlighted rows. Directory scans run off the UI thread. File system notifications trigger a refresh of the active folder where supported.

Clipboard paste uses a separate file operation path. It stops at reparse points and does not replace existing files. A failed operation can leave earlier copies at the destination. Use native drag and drop for cross-volume folder moves. Recycle Bin availability depends on the drive and Windows settings.

## Build and test

Install Rust with the x64 MSVC toolchain, Visual Studio C++ Build Tools, and the Windows SDK. Run these commands in the repository root.

```powershell
cargo build --release --locked
cargo test --release --locked
cargo clippy --locked --all-targets -- -D warnings
```

The executable is written to `target\release\Szklo.exe`. The tests use temporary directories and Windows Shell services.
