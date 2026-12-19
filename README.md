# Sable

A lightweight, monochrome desktop image editor written in Rust. Soft rounded
panels, monochrome traffic-light window controls and a single white accent give
it the feel of a native macOS creative app, while the whole UI stays strictly
black, white and grey.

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
| Rectangular / Elliptical marquee | `M` / `Shift+M` | Drag to select; selections clip brush, eraser, bucket, gradient, shapes and filters |
| Brush | `B` | Soft round brush with size, opacity and hardness; `[` / `]` change size |
| Eraser | `E` | Erases the active layer to transparency |
| Paint Bucket | `K` | Contiguous flood fill with adjustable tolerance |
| Gradient | `G` | Linear foreground → background gradient |
| Line / Rectangle / Ellipse | `U` / `Shift+U` | Anti-aliased outline or filled shapes |
| Text | `T` | Type the words in the options bar, then click to place them on a new layer |
| Eyedropper | `I` | Picks the foreground colour (`Shift`/`Alt` picks background) |
| Hand | `H` | Pan; or hold `Space` with any tool |
| Zoom | `Z` | Click to zoom in, `Alt+click` to zoom out |

**Layers** — add, duplicate, delete, reorder, rename (double-click), toggle
visibility, opacity, 8 blend modes (Normal, Multiply, Screen, Overlay, Darken,
Lighten, Add, Difference) and Merge Down.

**Image adjustments** — Desaturate, Invert, Brightness & Contrast, Gaussian
Blur, Unsharp Mask, Add Noise, Vignette, Pixelate, Threshold, Posterize. All
adjustable filters offer a live preview and can be cancelled. Crop to Selection,
Image Size, Flatten, flips and 90° rotations are also in the Image menu.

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
| Zoom in / out / Fit / 100 % | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` / `Ctrl+1` |
| Swap / reset colours | `X` / `D` |
| Brush size | `[` / `]` |

## Project layout

| File | Purpose |
| --- | --- |
| `src/main.rs` | Window creation (undecorated, rounded, auto-fitted to the monitor) |
| `src/theme.rs` | Monochrome palette and rounded egui styling |
| `src/platform.rs` | Platform touches: Windows 11 rounded corners / dark frame, window fit |
| `src/doc.rs` | Document model: layers, blend modes, selections, undo/redo history |
| `src/ops.rs` | Pixel operations: brush, line, bucket, gradient, SDF shapes, text |
| `src/filters.rs` | Adjustments and filters (selection-aware) |
| `src/project.rs` | `.sbl` project format and image export |
| `src/icons.rs` | Hand-drawn vector icon set |
| `src/app.rs` | Editor state machine: tools, drags, layers, files, clipboard |
| `src/ui.rs` | Top-level frame, title bar, shortcuts, canvas painting and overlays |
| `src/panels.rs` | Options bar, status bar, side panels, menus and dialogs |

## Limits

Canvases up to 8192 px per side and 30 megapixels, at most 128 layers. Undo
history keeps 60 steps within a ~512 MB budget. Text rendering uses a system
font (Segoe UI, Arial, Helvetica, DejaVu Sans or Liberation Sans).
