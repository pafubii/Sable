# Sable

A lightweight, monochrome desktop image editor written in Rust. Soft rounded
panels and a single white accent give it the feel of a native creative app,
while the whole UI stays strictly black, white and grey. It uses the standard
Windows title bar, so minimise, maximise, snap and close work the usual way.

**Dark and Light appearance** — switch any time from the View menu; the choice
is remembered between sessions and the native title bar follows along. Sable
opens and saves layered Photoshop (`.psd`) and GIMP (`.xcf`) projects as well
as its own `.sbl` files.

![Sable in light mode](docs/light-mode.png)

![Sable](docs/screenshot.png)

## Download

Grab the build for your system from the
[latest release](https://github.com/pafubii/sable/releases/latest):

| Platform | File | How to run |
| --- | --- | --- |
| Windows 10 / 11 | `sable.exe` | A single file with no installer and no dependencies — just run it. |
| Linux x86_64 | `sable-linux-x86_64.tar.gz` | Extract and run `./sable`. Needs a desktop with X11 or Wayland and OpenGL; file dialogs use `xdg-desktop-portal` (installed on stock GNOME, KDE, Xfce and most other desktops). A `sable.desktop` launcher and `sable.png` icon are in the archive. |
| macOS 11+ (Apple Silicon and Intel) | `sable-macos-universal.zip` | Unzip and move `Sable.app` to Applications. The app is not notarised, so the first time right-click it and choose **Open** (or allow it under System Settings → Privacy & Security). |

All three are built from the same source by GitHub Actions on each platform's
own runner (see `.github/workflows/build.yml`), so every release carries all
three files. The macOS app is a universal binary; shortcuts use the Command key
and menus show the Mac glyphs (⌘Z, ⇧⌘Z, ⌥⌫…).

## Running from source

```powershell
cargo run --release
```

or launch the built binary directly (`target\release\sable.exe` on Windows,
`target/release/sable` on Linux and macOS).

On Linux the build needs a few development packages (Debian / Ubuntu names):

```bash
sudo apt-get install libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libxrandr-dev libxi-dev libxcursor-dev libgl1-mesa-dev libegl1-mesa-dev
cargo build --release
```

On macOS, install the Xcode command-line tools and run `cargo build --release`.

## Features

**Tools** (left toolbar, hover for the shortcut)

| Tool | Key | Notes |
| --- | --- | --- |
| Move | `V` | Drags the active layer; arrow keys nudge by 1 px (`Shift` = 10 px) |
| Rectangular / Elliptical marquee | `M` / `Shift+M` | Drag to select; `Shift` adds to the selection, `Alt` subtracts, a plain click deselects |
| Lasso | `L` | Freehand selection; `Shift` adds, `Alt` subtracts |
| Magic Wand | `W` | Click to select similar pixels; tolerance, Contiguous or Global mode, `Shift` adds, `Alt` subtracts |
| Brush | `B` | Soft round brush with size, opacity and hardness; `[` / `]` change size |
| Clone Stamp | `S` | `Alt+click` sets the source, then paint to copy pixels from it; strokes stay lined up with the source |
| Dodge / Burn | `O` | Dodge lightens, Burn darkens, with size and strength controls |
| Eraser | `E` | Erases the active layer to transparency |
| Paint Bucket | `K` | Contiguous flood fill with adjustable tolerance |
| Gradient | `G` | Linear foreground → background gradient |
| Line / Rectangle / Ellipse | `U` / `Shift+U` | Anti-aliased outline or filled shapes |
| Text | `T` | Type the words in the options bar, then click to place them on a new layer |
| Eyedropper | `I` | Picks the foreground colour (`Shift`/`Alt` picks background) |
| Hand | `H` | Pan; or hold `Space` with any tool |
| Zoom | `Z` | Click to zoom in, `Alt+click` to zoom out |

Selections are now full pixel masks: marching-ants outlines follow any shape,
and every tool, fill and filter respects the selected pixels. **Fill with
Foreground** and **Fill with Background** fill the selection in one action, and
**Stroke Selection** draws an outline around it (width, opacity and colour).

**Layers** — add, duplicate, delete, reorder, rename (double-click), toggle
visibility, opacity, 19 blend modes (Normal, Multiply, Screen, Overlay, Darken,
Lighten, Add, Difference, Color Dodge, Color Burn, Linear Burn, Hard Light,
Soft Light, Vivid Light, Linear Light, Pin Light, Subtract, Divide, Exclusion),
Merge Down and Merge Visible.

**History** — the sidebar lists every step by name (including "Initial state");
click any entry to jump back or forward, or use `Ctrl+Z` / `Ctrl+Shift+Z`.

**Transform** — Free Transform (`Ctrl+T`) scales, rotates and moves the active
layer with a live preview: width/height percentages, a rotation angle, X/Y
offsets, quick 90° rotate buttons and Reset. Pixels that fall outside the
canvas after scaling or rotating become transparent.

**Image menu** — Desaturate, Invert, Auto Contrast, Levels…, Curves…,
Hue/Saturation…, Brightness & Contrast…, Exposure…, Vibrance…, Color
Balance…, Crop to Selection, Image Size…, Canvas Size… (grow or shrink around
one of nine anchors), Flatten Image, flips and 90° rotations.

**Filter menu** — Gaussian Blur, Unsharp Mask, Add Noise, Motion Blur… (distance
and angle), Radial Blur (zoom)…, Twirl…, Ripple…, High Pass…, Emboss, Find
Edges, Vignette, Pixelate, Threshold and Posterize, all with live preview and
cancel.

**Adjustment dialogs** — Levels, Curves, Hue/Saturation, Brightness & Contrast,
Exposure (stops and offset), Vibrance and Color Balance (cyan/red,
magenta/green, yellow/blue) all preview live on the active layer.

**Adjustment dialogs** — Levels shows a live histogram with input black/white,
gamma, input white, output black and output white, plus Auto levels and Reset.
The Curves dialog has an interactive tone curve drawn over the image histogram
(click to add a point, drag to shape the curve, double-click a point to remove
it) plus Brighten midtones / Darken midtones / S-curve presets. Hue/Saturation
offers hue, saturation and lightness. All three preview live and can be
cancelled.

**Colours** — a monochrome 11-step ramp; `X` swaps foreground/background, `D`
resets them to black and white.

**Files**

- Open PNG, JPEG, BMP, GIF, TIFF, WebP or ICO images as a new flattened layer.
- Open layered projects: Sable `.sbl`, Adobe Photoshop `.psd` / `.psb` and GIMP
  `.xcf`. Layers keep their names, stacking order, visibility, opacity and blend
  mode. Photoshop layer groups are flattened on import and layer masks are
  applied to the layer's alpha; GIMP masks are applied too. Pixel layers and
  RGB / grayscale / indexed 8-bit XCF files are supported.
- Save layered projects as `.sbl`, Photoshop `.psd` or GIMP `.xcf` — pick the
  format in Save As. PSD files are written as 8-bit RGB with a merged preview
  that other viewers can show; XCF files use RLE-compressed tiles and open in
  GIMP. Adjustment layers, text layers and smart objects without pixels are
  skipped on import.
- Export the flattened image as PNG, JPEG, BMP or TIFF.
- Unsaved changes are protected with a Save / Don't Save / Cancel prompt.

**View** — Fit to window, zoom to pointer with `Ctrl` + scroll (plain scroll
pans), actual size, a guides overlay, a live zoom readout, and the Dark / Light
appearance switch.

## Keyboard shortcuts

On macOS use ⌘ wherever the table says `Ctrl` and ⌥ where it says `Alt`; the
menus and tooltips show the Mac glyphs automatically.

| Action | Shortcut |
| --- | --- |
| New / Open / Save / Save As | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Export image | `Ctrl+Shift+E` or `Ctrl+Alt+S` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Shift+Z` or `Ctrl+Y` |
| Select All / Deselect / Invert Selection | `Ctrl+A` / `Ctrl+D` / `Ctrl+Shift+I` |
| Cut / Copy / Paste as new layer | `Ctrl+X` / `Ctrl+C` / `Ctrl+V` |
| Clear selected pixels | `Delete` / `Backspace` |
| Fill with foreground / background | `Alt+Delete` / `Ctrl+Delete` |
| Stroke selection (2 px outline) | `Ctrl+Shift+Enter` |
| Free Transform | `Ctrl+T` |
| New layer | `Ctrl+Shift+N` |
| Tools | `V M L W B S O E K G U T I H Z` |
| Zoom in / out / Fit / 100 % | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` / `Ctrl+1` |
| Swap / reset colours | `X` / `D` |
| Brush size | `[` / `]` |

## Project layout

| File | Purpose |
| --- | --- |
| `src/main.rs` | Window creation (native title bar, auto-fitted to the monitor) |
| `src/theme.rs` | Runtime Dark / Light monochrome palettes, saved preference and rounded egui styling |
| `src/platform.rs` | Platform touches: title bar dark/light appearance (Windows DWM, macOS / Wayland window theme), window fit, Mac shortcut glyphs |
| `packaging/` | Linux `.desktop` launcher and macOS `Info.plist` |
| `.github/workflows/build.yml` | Builds Windows, Linux and macOS binaries on native runners and attaches them to tagged releases |
| `assets/`, `tools/make_icon.py`, `build.rs` | App icon (`.png`, `.ico`, `.icns`) drawn by the script; `build.rs` embeds it in the Windows exe |
| `src/doc.rs` | Document model: layers, blend modes, pixel-mask selections, labelled undo/redo history |
| `src/ops.rs` | Pixel operations: brush, clone, dodge/burn, line, bucket, gradient, SDF shapes, text, stroke, transform |
| `src/filters.rs` | Adjustments and filters (selection-aware), Levels, Curves, Hue/Saturation |
| `src/project.rs` | `.sbl` project format, PSD / XCF dispatch and image export |
| `src/psd.rs` | Photoshop `.psd` / `.psb` read and write (via `ag-psd`) |
| `src/xcf.rs` | GIMP `.xcf` read and write (own RLE / zlib tile codec) |
| `src/icons.rs` | Hand-drawn vector icon set |
| `src/app.rs` | Editor state machine: tools, drags, layers, files, clipboard |
| `src/ui.rs` | Top-level frame, header, shortcuts, canvas painting and overlays |
| `src/panels.rs` | Options bar, status bar, side panels, menus and dialogs |

## Limits

Canvases up to 8192 px per side and 30 megapixels, at most 128 layers. Undo
history keeps 60 steps within a ~512 MB budget. Text rendering uses a system
font (Segoe UI, Arial, Helvetica, DejaVu Sans, Liberation Sans or Noto Sans).
The appearance preference is stored in `%APPDATA%\Sable\settings.ini` on
Windows, `~/Library/Application Support/Sable/settings.ini` on macOS and
`~/.config/sable/settings.ini` on Linux.
