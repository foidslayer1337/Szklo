<p align="center"><img src="Szklo.png" alt="Szkło folder icon" width="104"></p>
<h1 align="center">Szkło</h1>
<p align="center">A native Windows 11 file manager built in Rust. Browse in tabs, drag files between folders and tune the glass effect to suit your desktop.</p>
<p align="center"><a href="https://github.com/foidslayer1337/Szklo/raw/refs/heads/main/Szklo.exe"><strong>Download Szkło for Windows x64</strong></a> · <a href="#keyboard-shortcuts">Keyboard shortcuts</a> · <a href="#build-and-test">Build from source</a></p>

<p align="center"><img src="docs/szklo.png" alt="Szkło with its context menu open. The bars and the menu are glass lenses above the files." width="885"></p>
<p align="center"><sub>Rendered by the application over a sample background. On your PC the desktop shines through.</sub></p>

## What's new in 0.6.0

**Liquid Glass, for real.** The toolbar, the status pill, menus and dialogs are now lenses. They blur, tint and bend what lies below them, with a bright rim and a slight colour split at the edge. Files scroll underneath. You can set dimming, shine, refraction and the accent colour.

**What a file manager needs:**

- Four views: a list and three sizes of icons with thumbnails. Drives show how full they are.
- A preview pane (**Alt+P**) and Quick Look (**Space**) for pictures, text and code.
- Search in the current folder or in everything below it, with `*` and `?`.
- **Undo and redo** for copying, moving, renaming, deleting, creating and archives.
- The Recycle Bin as a place of its own: restore, delete for good, empty.
- ZIP archives: create and extract with progress and a cancel button. Other formats are extracted by the `tar.exe` that Windows includes.
- Rename in place, or many files at once with a number. New text file, duplicate, create shortcut, copy as path, open a terminal, open a new window.
- Select by dragging a box, invert the selection, or type the start of a name.
- The full Windows context menu is one entry away (**Shift+F10**), with every extension you have installed.
- Tabs and the window position return at the next start. Closed tabs can be reopened.

**Faster.** Only the pixels that changed are drawn again. Scrolling a full HD window at 150% scaling took about 6 ms per frame on the development machine. The window uses no CPU while idle.

## Getting started

Download and run **Szklo.exe** or build it from source. This portable build is unsigned and requires no installer. Pass a folder as the first argument to open it directly, for example `Szklo.exe "D:\Pictures"`. Szkło runs as a standalone application and leaves your default Windows shell and Windhawk settings unchanged.

Open **Wygląd** (Appearance) at the bottom of the sidebar or press **Ctrl+,**. Choose **English** or **Polski**. The language changes immediately. Windows dialogs, file names, and system error messages may follow the system language.

## Tabs and file transfers

- Click **+** to open This PC. Middle-click a folder, a drive or a pinned location to open it in a new tab. Middle-click a tab to close it.
- Each tab keeps its own history, filter, sort order, selection and scroll position. Inactive tabs release their directory listings. Returning to a tab loads its current contents.
- Drag one or more files onto a folder, a pinned location, the Up arrow, a tab showing a folder, or empty space in the current folder. This PC itself is not a storage destination.
- Drag files to or from the Windows desktop and other applications. A floating preview shows the file name, icon, item count and the current operation. Hold **Ctrl** to request a copy or **Shift** to request a move. Press **Esc** to cancel a drag.
- Windows does the copying and moving, so its progress window and its questions about name conflicts look the way you know them. A copy placed next to its original gets a new name.

## Browsing

Right-click empty space to pin the current folder, right-click a pin to remove it. Downloads groups entries by the local day of their last modification. Click a column header to sort, or use the view menu in the toolbar. Hold **Ctrl** and turn the wheel to change the view.

The search box filters names in the current folder as you type. The button inside it, or **Ctrl+E**, searches all folders below as well and shows up to 20,000 results.

The view menu also toggles hidden files and folder sizes. Size calculation runs in the background and skips nested reparse points. Results can be incomplete for inaccessible or cloud-backed directories.

Files that only exist in the cloud are never downloaded for a thumbnail or a preview.

## Appearance

| Material | Look |
| --- | --- |
| Liquid Glass | Lenses above Windows Acrylic that bend and blur what lies below them |
| Acrylic | Flat frosted panels with smaller corners |
| Mica | Picks up the desktop wallpaper |
| Solid | No transparency |

Windows controls the blur behind the window and may disable transparency in some configurations. Animations follow the Windows setting **Animation effects**.

**File icons** switches between three styles. **Built-in** draws 19 original icons at the exact size needed. **Windows** asks the Shell for the icons of your installed apps. **Monochrome** uses line icons.

Settings and pins are stored in `%LOCALAPPDATA%\Szklo\ustawienia.txt`, open tabs in `sesja.txt` next to it. Settings from earlier versions are supported.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| Enter / Ctrl+Enter | Open / open the folder in a new tab |
| Space | Quick Look. Arrows move to the next file |
| Alt+P | Preview pane |
| Ctrl+Shift+O | Open the selected file with another app |
| Ctrl+Shift+1 through Ctrl+Shift+4 | List / small, medium, large icons |
| Ctrl+T / Ctrl+W / Ctrl+Shift+T | Open a tab / close it / reopen a closed one |
| Ctrl+N | New window |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 through Ctrl+8 / Ctrl+9 | Select a numbered tab / the last tab |
| Ctrl+L | Edit the path. Tab completes folder names |
| Ctrl+F / Ctrl+E | Filter the folder / search below it |
| Alt+Left / Right / Up | Back / forward / parent folder |
| Ctrl+click / Shift+click | Toggle selection / select a range |
| Ctrl+A / Ctrl+Shift+I | Select all / invert the selection |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy / cut / paste |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+Shift+C | Copy paths |
| Ctrl+Shift+N | Create a folder |
| F2 | Rename. Several selected files are numbered |
| Delete / Shift+Delete | Move to the Recycle Bin / delete for good |
| Alt+Enter | Show properties |
| Shift+F10 | Windows context menu |
| Ctrl+` | Open a terminal here |
| Ctrl+H / F5 | Toggle hidden items / refresh |
| Ctrl+, | Appearance and language |

## Implementation notes

The interface is drawn by a small software compositor into one bitmap with an alpha channel, and DWM blends it over the blurred desktop. Every shape is anti-aliased from a distance function. A lens takes a reduced copy of the picture below it, blurs it, and samples it with an offset that grows towards the rim. Text and icons are rasterised once and then reused.

Each change records the area it touches. A repaint covers only that area and grows to whole lenses where it meets one. A test compares such partial repaints with a complete one, pixel by pixel. The window releases its bitmap when minimized or after four seconds without painting.

Thumbnails and Windows icons come from a short-lived copy of Szkło, so codecs and Shell extensions cannot slow down or crash the window. It ends after 1.5 seconds without work. Pictures without a Shell thumbnail are decoded with the codecs of Windows. The cache holds up to 40 MB.

Directory scans, searches, previews and file operations run on background threads. File system notifications refresh the active folder where supported.

Undo removes a copy by moving it to the Recycle Bin, and brings deleted files back from there. It refuses to overwrite a file that has taken the old place in the meantime. Files deleted for good cannot be brought back. Extracted archives cannot write outside their new folder. Recycle Bin availability depends on the drive and Windows settings.

## Build and test

Install Rust with the x64 MSVC toolchain, Visual Studio C++ Build Tools, and the Windows SDK. Run these commands in the repository root.

```powershell
cargo build --release --locked
cargo test --release --locked
cargo clippy --locked --all-targets -- -D warnings
```

The executable is written to `target\release\Szklo.exe`. The tests use temporary directories and Windows Shell services.

The GNU toolchain works as well, also from Linux with MinGW-w64: `cargo build --release --locked --target x86_64-pc-windows-gnu`. The included `Szklo.exe` was built this way.

`cargo test --release speed -- --ignored --nocapture` prints what a frame costs on your machine.
