# Domino-Marker Making

Created by @mrtnbdnt.

Open-source marker making (pattern nesting) for garment cutting rooms. It is written in Rust and
runs on Windows 10 and 11. The app is a single `domino.exe` of about 6 MB. The installer is per-user,
so it needs no administrator rights.

## Install

- **Setup:** run `Domino-Modaros-Setup-<version>.exe`. It installs Domino-Marker Making and Modaros
  (pattern making) together. A setup window walks through Welcome, Options, Installing and Finish. No
  administrator rights are needed.
  - It installs to `%LOCALAPPDATA%\Programs\Domino-Marker Making` (you can change the folder on the
    Options page) and adds Start menu and desktop shortcuts for both (these can be turned off).
  - An earlier Domino-only install is updated where it is.
  - `.dfm` markers open in Domino and `.mdro` patterns in Modaros. "Open with" offers Domino for `.dxf` and
    Diamino `.PLX` order files, and Modaros for `.dxf` and Modaris `.MDL` models.
  - It removes an older install made under the old name "Domino Fashion" (0.1.0). If that old app is
    open at the time, its folder is left behind and setup says where it is.
  - The programs offer new versions by themselves (About > Look for updates).
  - Close both programs before you run setup by hand; setup says so if one is open and changes nothing.
  - Remove both from Settings → Apps. Files you saved in the program folder stay.
  - For IT deployment: `/S` installs silently, and `uninstall.exe /uninstall /S` removes silently. A silent run
    that fails exits with code 1 and writes the reason to `%TEMP%\domino-setup.log`.
- **Portable:** unzip `Domino-Modaros-<version>-portable.zip` and run `domino.exe` or `modaros.exe`. Nothing
  is installed.

## Screen layout

From top to bottom:

1. **Menu bar:** File, Edit, Display, Tools, Motif tools, ℹ.
2. **Chart:** the pieces still to place, with the copies left under each. Page and Group (size
   filter) controls sit on the right.
3. **Data zone:**
   - First row: Marker name, Length, Width, Posit., Page, Used, Effic., Scale, VariP/Rot., Mirror,
     Spacing (F2), Lay-up, Lowering (F3), Pairing (F10/F11).
   - Second row: Piece, Size, Code, Model, Variant, Orientation and Position of the current piece.
4. **Marker zone:** the fabric, the end-of-marker bar and the efficiency bars.
5. **Function column** on the right, and a **status line** at the bottom.

## What it does

**Pieces in**
- Opens patterns straight from **Modaros** (`.mdro`) and **Modaris** (`.MDL`): File → *Import pieces*. You choose the
  sizes, how many garments of each, and the cloth. How many of each piece a garment needs, and which come as left and
  right, is filled in when the pattern says so. Seam allowances and pleats are in the outlines.
- Imports pattern pieces from **DXF-AAMA / ASTM** files (Modaris, Gerber, Optitex, Audaces and
  others can export them). It reads piece names, sizes, quantities and grain lines.
- Plain DXF also works: every closed shape becomes a piece.
- Each piece is turned so its grain line runs along the marker.

**Automatic placement**
- **Automatic finishing (F9)** places everything left in the chart.
- **Optimizer** makes several tries and keeps the shortest marker.
- **Shaker** compacts the placed pieces towards the start of the marker.

**Hand placement**
- Click a chart piece, then click the marker to drop it. With automatic lowering on, it slides to
  the start and to the edge.
- **Moving and turning:** drag pieces, pack them with the arrow keys, nudge them with
  Ctrl+Arrow, rotate 90° (Num 5), or fine-rotate (Num 9 / Num 3).
- **Symmetry:** X / Y.
- **Copies:** duplicate (.), complete duplication of a garment (*), reject to the chart (Num 7), or
  go back to the previous position (Num 1).
- **Alignment:** align on the fabric centre or edges (F8), or with the nearest piece (F6 /
  Shift+F6).
- **Work bars:** H / V add bars, with measurements between them.
- **Forced placement:** 0 then Enter places a piece even where it overlaps.

**Diamino orders (.PLX)**
- File → Open Diamino order reads the order: marker name, fabric width, spacing, the models,
  sizes and garment counts, and the background image.
- Piece shapes come from a DXF-AAMA export of each model, named after the model (for example
  `STYLE-01 B.dxf`) and placed next to the `.PLX`. If one is missing, Domino asks for it.
  Quantities are pieces per garment × garments in that size.

**Advanced tools (Tools and Motif tools menus)**
- **Marriage (F5):** Shift+click several pieces, then F5. They move as one; F5 again divorces.
- **Slicing:** opens or closes a gap across or along the marker at a line.
- **Cut piece:** splits a piece in two across or along the grain, with a seam allowance.
- **Fuse block:** turns a piece into a rectangle, convex or adjusted block with a margin and
  shrinkage.
- **Analogies:** swap one size for another in place, or re-fit the marker to another fabric width.
  Pieces that no longer fit go back to the chart and are placed again.
- **Add another marker at the end**, optionally turned 180°.
- **Lay-up:** open, face to face, folded or tubular. Two-ply lay-ups need half the copies.
  Pieces marked "On fold" must touch the fold.
- **Pairing (F10 / F11):** placing a left/right piece brings its mirrored pair along.
- **Motif matching:** set the stripe or check repeat, give pieces a motif point, and they snap to the
  repeat when placed. Automatic placement honours it.
- **Background image:** a picture of the fabric, tiled under the marker.
- **Groups:** give pieces a group name in Additions / deletions; the chart filter and F1 use it.

**Checks**
- Overlaps and pieces off the fabric show in red.
- Overlap check window (Shift+F4), which also lists fold and motif rule breaks (orange), and piece
  information (Shift+F5).
- Print data includes the lay-up, cut counts per piece and the cutting length.

**Settings**
- **Rotation rules:** fixed (one-way fabric), 0°/180°, or every 90°.
- **Mirroring:** left/right pairs mirror every second copy.
- **Spacing:** contact or gap.

**Out**
- **AAMA / ASTM DXF marker** for Diamino, Gerber or Optitex: each piece is a block, and each
  placed copy is an INSERT with its position, rotation and mirror. "Pieces only" writes an AAMA
  pattern.
- **HP-GL `.plt`** for plotters, plain **DXF** for cutters, print data, and a PNG image of the
  marker.

**Files**
- Opens `.dfm` markers and AAMA DXF markers from other systems. Saves as `.dfm` (JSON).
- Undo and redo go back 100 steps.

Help → Keyboard and mouse (Ctrl+H) lists every shortcut.

**English or Bahasa Indonesia:** Display → *Language / Bahasa*. The words are in [assets/bahasa.txt](assets/bahasa.txt);
corrections are welcome.

## Using it with Diamino

Domino reads and writes Diamino's marker file, the `.PLX` (text), so a marker can go from
Diamino to Domino and back. Tested with DiaminoFashion V6R2 SP9.

1. Keep the `.PLX` with Diamino's model files (`.MDL`), as Diamino's own folder already does. Nothing
   needs to be exported or set up in Diamino.
2. **In Domino:** File → *Open Diamino order or marker (.PLX)…*. The pieces come from the models:
   placed pieces open where Diamino put them, and pieces still in Diamino's chart wait in Domino's
   chart (F9 places them). Models that keep only a sewing
   line and seam allowances open as an order: their pieces wait in the chart. Without the models, Domino uses Diamino's DXF export (`NAME.dxf` next to
   the PLX, from Edit → *Export as DXF*), and failing that it opens the PLX as an order.
3. Edit the marker: move, turn, mirror, return pieces to the chart, place them again.
4. File → *Save as Diamino marker (.PLX)…*. Keep the file in the folder Diamino reads the models
   from (the dialog starts there).
5. **In Diamino:** File → Open, then type the marker name.

What changes:
- **Rewritten:** the placements, length, efficiency, name and date.
- **Byte for byte as before:** everything else in the `.PLX`, including untouched pieces.

Limits:
- Diamino stores quarter turns only, so a piece with a fine rotation can't be saved this way.
- Copies added in Domino (duplicates) aren't in Diamino's order, so they're left out, with a note.
- A marker made from scratch in Domino can't become a Diamino marker yet. Diamino needs its own
  model files (`.MDL`) for the pieces.

Overlaps under 0.3 mm don't count as problems. Diamino rounds touching pieces to 0.1 mm, so its own
markers contain overlaps that small.

`cargo run --example diamino_check -- NAME.PLX models` (or `NAME.PLX NAME.dxf`) imports, saves again
unchanged, and compares every placement; add `nest OUT.PLX` to place everything as F9 does and save.
`cargo run --example mdl_check -- MODEL.MDL` lists a model's pieces.

Model shapes match Diamino's own outlines within 0.4 mm (Lectra's PANTALON sample, two sizes):
Diamino draws Modaris curves itself, and Domino rebuilds them from the same points.

**Other systems (Gerber, Optitex, …):** File → Export → *Marker for Gerber / Optitex (AAMA DXF)*.
Diamino itself can't open a placed AAMA marker.

## Building

```
cargo build --release              # target/release/domino.exe
cargo test                         # core tests (geometry, DXF, AAMA markers, nesting, export)
pwsh -File build-installer.ps1     # dist/Domino-Modaros-Setup-<v>.exe and the portable zip (needs ../modaros)
cargo test --release -p domino-setup   # installs, updates and removes in a test folder and registry key
cargo run --example read_plx -- <order.PLX>   # prints what Domino reads from a Diamino order
cargo run --example make_sample    # regenerates samples/demo-shirt-aama.dxf
```

Requires Rust 1.88+ and, on Windows, the Visual Studio C++ build tools.

## Code layout

| File | Purpose |
|---|---|
| `src/geom.rs` | Points, polygons, overlap test, triangulation, orientation with fine rotation |
| `src/dxf.rs` | ASCII DXF reader (including INSERT) and DXF-AAMA piece extraction |
| `src/aama.rs` | AAMA / ASTM marker export and import |
| `src/model.rs` | Marker document: pieces, copies, lay-up, marriage, slicing, cutting, fuse blocks, analogies, motif rules |
| `src/nest.rs` | Automatic placement (fold- and motif-aware), Optimizer, Shaker |
| `src/plx.rs` | Diamino `.PLX` order reader |
| `src/export.rs` | HP-GL, plain DXF and print data |
| `src/app.rs`, `src/theme.rs` | Desktop UI (egui) and the glass theme |
| `src/icon.rs` | App icon, drawn in code |
| `installer/` | Per-user setup program that holds the release exes of Domino and Modaros |

## Not done yet

- **Writing Lectra `.MDL` models** is not possible. Domino can only read them. Modaros can save one that it opened.
- When a model grades in two ways (such as size and leg length), *Import pieces* offers only the first.
- **Lower ply** and **variant analogy** are not implemented.
- **Special key programming** and **FlashMark** are not implemented.
