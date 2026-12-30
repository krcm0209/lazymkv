# The desktop app's fonts and pictures

## Fonts

The fonts come from <https://github.com/google/fonts>, commit `d50d12f162efc7bde4ce60f64b03949c56c9f317`. They are
copied without any change. Each is under the SIL Open Font License 1.1; its licence text is beside it. The hashes are
git blob hashes, which `git hash-object` prints.

| File | Path at that commit | Blob hash |
|---|---|---|
| `fonts/Anton-Regular.ttf` | `ofl/anton/Anton-Regular.ttf` | `4d65707db9d8663ccfa99cd28cd3a4e0025be178` |
| `fonts/Anton-OFL.txt` | `ofl/anton/OFL.txt` | `93feddee37145696e123ea65a6772cab09663f9e` |
| `fonts/Jersey10-Regular.ttf` | `ofl/jersey10/Jersey10-Regular.ttf` | `6870bfd222d1fa0c32a20c1d348320bb9a04b9ed` |
| `fonts/Jersey10-OFL.txt` | `ofl/jersey10/OFL.txt` | `f83e6da673a79cebd72b1e61109012225aec93a7` |
| `fonts/Barlow-Regular.ttf` | `ofl/barlow/Barlow-Regular.ttf` | `bb3faec4e243e812b288fbfb9235b12ea781eee4` |
| `fonts/Barlow-Medium.ttf` | `ofl/barlow/Barlow-Medium.ttf` | `d546e7a376da63b119bfbf67bc3e8bdee0172316` |
| `fonts/Barlow-SemiBold.ttf` | `ofl/barlow/Barlow-SemiBold.ttf` | `7c974a4aa67c689a4b2a844b48f624cb4eeaa6bd` |
| `fonts/Barlow-Bold.ttf` | `ofl/barlow/Barlow-Bold.ttf` | `2f20cbe667ca5cd871410dc50dc4b1a30c1d6267` |
| `fonts/Barlow-OFL.txt` | `ofl/barlow/OFL.txt` | `2f22ba6ca4dbc12145ae40b14c3368f387cba0e2` |

## Pictures

The pictures belong to lazymkv and are under its MIT licence. The outlines of the name were made from the font Tilt
Neon (SIL Open Font License 1.1), which puts no condition on documents and pictures made with it. The font itself is
not part of lazymkv.

The app draws `name.svg`, `name-off.svg` and `carpet.svg` with GPUI, which reads SVG with usvg. So they use no text,
fonts, style sheets, scripts, filters or files outside themselves.

### `name.svg`

The word "lazymkv" in pink, with a glow. The viewBox is 444 by 177 units; 100 units are the font's size. The file's
width and height are 0.38 of that, which is the name at 38 px. The first letter's ink begins 49 units from the left
edge: 42 units of room for the glow, which is around the whole word, and the 7 that the font leaves beside an "l".

The outlines are those of Tilt Neon's default instance, from `ofl/tiltneon/TiltNeon[XROT,YROT].ttf` at the commit
above (blob `2cbff4386f663efd9caaa20dfd4fde9f333b6e89`). A short script read the font's `cmap`, `loca`, `glyf` and
`hmtx` tables, placed the letters by their advance widths and wrote each quadratic curve as `Q`.

The glow follows the design's drawings, which blur the letters by 8 px at 38 px with an opacity of 0.8. Here a pink
rectangle shows through a mask. In the mask the same outline is stroked 20 times with round joins, from 83.6 units
wide and nearly black to 2.2 wide and a grey of 20 percent. The strokes are opaque, so each covers the one before it.
Many faint strokes laid over each other would be rounded at every step in 8-bit color, which turns the pink red.

The glow is 0.2 at the letters and fades to nothing 16 px away. Unlike a blur it does not add up between letters, so
there and inside the "a" it is fainter than in the drawings. The letters keep a contrast of at least 5 against it.

### `name-off.svg`

The same outlines in the grey of a tube that is off, without a glow, for as long as lazymkv does not run. The size
and the room around the letters are those of `name.svg`, so nothing moves when one takes the place of the other.

### `carpet.svg`

The strip of carpet at the bottom. The tile is 420 by 112 units, and it repeats sideways: no shape crosses its left or
right edge. It has no ground of its own: it lies on the page's black. The shapes are those of the design's drawings.

### `icons/`

`ready`, `working`, `needs-you` and `cannot-work` are the tray icon's four states, after the design's `tray.svg` with
its colors for a dark theme. They stand on a dark tile of their own, so they show on a light and on a dark taskbar.
They differ in shape, so they can be told apart without color. A thin dark edge sets the badge off from the disc.

`app` is the program's own icon: the disc of `ready`, in the name's pink, with a glow and a ring around its hole.

Each `.ico` holds 16, 20, 24, 32, 48 and 256 px. The `.svg` beside it is the drawing of the large sizes (32, 48 and
256). The pictures of 16, 20 and 24 px come from the drawings in `icons/small/`, named `<name>-<size>.svg`. Those are
drawn on their own, with their edges on whole pixels: the glow and the ring of `app` are left out, the badge is larger
for its disc, and its mark is made of whole pixels. The pictures below 256 px are 32-bit bitmaps with a mask, the one
of 256 px is a PNG.

To make them again: draw each SVG on a canvas at the wanted size in a browser (headless Chrome was used), take the
pixels, and put them into an `.ico` file.
