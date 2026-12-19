# Sable

A lightweight, monochrome desktop image editor written in Rust. Soft rounded
panels and a single white accent give it the feel of a native creative app,
while the whole UI stays strictly black, white and grey. It uses the standard
Windows title bar, so minimise, maximise, snap and close work the usual way.

![Sable](docs/screenshot.png)

## Download

Grab the ready-to-run Windows build from the
[latest release](https://github.com/pafubii/sable/releases/latest):
`sable.exe` is a single file with no installer and no dependencies.

## Running from source

```powershell
cargo run --release
```

or launch the built binary directly:

```
target\release\sable.exe
```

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
visibility, opacity, 8 blend modes (Normal, Multiply, Screen, Overlay, Darken,
Lighten, Add, Difference), Merge Down and Merge Visible.

**History** — the sidebar lists every step by name (including "Initial state");
click any entry to jump back or forward, or use `Ctrl+Z` / `Ctrl+Shift+Z`.

**Transform** — Free Transform (`Ctrl+T`) scales, rotates and moves the active
layer with a live preview: width/height percentages, a rotation angle, X/Y
offsets, quick 90° rotate buttons and Reset. Pixels that fall outside the
canvas after scaling or rotating become transparent.

**Image menu** — Desaturate, Invert, Auto Contrast, Levels…, Curves…,
Hue/Saturation…, Brightness & Contrast…, Crop to Selection, Image Size…,
Canvas Size… (grow or shrink around one of nine anchors), Flatten Image, flips
and 90° rotations.

**Filter menu** — Gaussian Blur, Unsharp Mask, Add Noise, Emboss, Find Edges,
Vignette, Pixelate, Threshold and Posterize, all with live preview and cancel.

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
- Save layered projects as `.sbl` (lossless PNG-encoded layers).
- Export the flattened image as PNG, JPEG, BMP or TIFF.
- Unsaved changes are protected with a Save / Don't Save / Cancel prompt.

**View** — Fit to window, zoom to pointer with `Ctrl` + scroll (plain scroll
pans), actual size, a guides overlay, and a live zoom readout.

## Keyboard shortcuts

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
| `src/theme.rs` | Monochrome palette and rounded egui styling |
| `src/platform.rs` | Platform touches: Windows 11 rounded corners / dark frame, window fit |
| `src/doc.rs` | Document model: layers, blend modes, pixel-mask selections, labelled undo/redo history |
| `src/ops.rs` | Pixel operations: brush, clone, dodge/burn, line, bucket, gradient, SDF shapes, text, stroke, transform |
| `src/filters.rs` | Adjustments and filters (selection-aware), Levels, Curves, Hue/Saturation |
| `src/project.rs` | `.sbl` project format and image export |
| `src/icons.rs` | Hand-drawn vector icon set |
| `src/app.rs` | Editor state machine: tools, drags, layers, files, clipboard |
| `src/ui.rs` | Top-level frame, header, shortcuts, canvas painting and overlays |
| `src/panels.rs` | Options bar, status bar, side panels, menus and dialogs |

## Limits

Canvases up to 8192 px per side and 30 megapixels, at most 128 layers. Undo
history keeps 60 steps within a ~512 MB budget. Text rendering uses a system
font (Segoe UI, Arial, Helvetica, DejaVu Sans or Liberation Sans).
