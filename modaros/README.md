# Modaros

Pattern making for garments, with the screen layout of Modaris V8R1 in a glass look. It is installed
together with Domino-Marker Making.

## What works

- Open Modaris models (`.MDL`) and DXF-AAMA/ASTM patterns, and save them as Modaros patterns (`.mdro`).
- Save a model you opened from an `.MDL` as a new `.MDL` for Modaris: choose `.mdl` in the save window. The file is
  read back and compared in every size before it is kept. The file you opened is never changed.
- **New patterns** (`File` > `New`): choose the sizes and the base size, or type your own. A pattern that starts here has
  grading, seam allowances, pieces and all other tools, like an opened model. **Rename Sizes** (`F7`) changes the sizes
  later.
- Sheets: new, copy, delete, rename, arrange, next, previous, show only some.
- Zoom with the mouse wheel, `>`, `<`, or a box (`Enter`). Hold the middle button to move around.
- Show or hide curve points, notches, title blocks, the grid and the scale. Lengths in mm, cm or inches.
- Undo with `Ctrl+Z`. If the program or the computer stops, your work is offered again at the next start.
- **Reshape** (`F3`, then `r`): drag a point, or click it and type the X and Y distance. Lines, notches and
  pieces linked to the point follow. Points that Modaros works out from others say why they cannot be moved.
- Redo with `Ctrl+Y`.
- **Insert Point** (`F3`, then `Alt+7`): click on a line to add a point.
- **Attach** (`F3`, then `(`): click the end of a line, then a point. The lines share that point from then on.
  **Detach** (`F3`, then `)`): click a line close to a shared point to give it a point of its own.
- **Deletion** (`F3`, then `Del`): click a point, a notch or a line to delete it. Modaros says so when something
  else still needs it.
- **Straight** (`F1`, then `0`): click the two ends of a line, or click one and type how far away the
  other is in X and Y. Click a point to join the line to it. A line may run past the edge of its sheet.
- **Curve** (`F1`, then `Shift+S`): click the points, then double-click or press Enter to finish. Esc drops the curve.
- **Notch** (`F2`, then `c`): click on a line. The notch points into the piece, and goes on every piece that has
  this place on its outline. On the sheet of a piece it goes on that piece only.
- **Cutting out a piece** (Seam: `F4`, then `o`): click inside each area of the drawing that belongs to the piece, give
  it a name and press `Enter`. The piece follows its lines: moving a point, grading and seam allowances go on working.
  Without a grain line the piece lies on the cloth as it is drawn.
- **Grain line** (Axis: `F4`): click its two ends on a piece. A line that is nearly level, upright or at 45 degrees is made
  exactly so. A piece cut out of a pattern that started in Modaros begins with a level one.
- **Quantities** (Variant: `F8`, then `*`): how many of each piece a garment needs, single or in left and right pairs, and
  of which cloth. Domino uses these numbers.
- **Seam allowance**: the cut line is drawn around every piece (`Alt+F9` hides it). **Line Seam** (`F4`, then `Shift+U`):
  click a line and type its width.
- **Assistant**: the round button at the bottom right. It shows the measurements of the piece you work on and checks
  the pattern: lines that almost meet, outlines that do not close, sizes that grow the wrong way, pieces without a
  grain line or seam allowance, and sides that seem to belong together but do not fit in every size. **Do two sides
  fit?** compares two sides that you click. It never changes your pattern.
- **English or Bahasa Indonesia**: `Config.` > `Language / Bahasa`. The words are in
  [assets/bahasa.txt](assets/bahasa.txt); corrections are welcome.
- **Nest** (`F9`): all sizes on top of each other, or one of them.
- **Control** (`Ctrl+G`), then click a point: a table of how far it moves in each size. Type new numbers and press
  Apply. The base size stays as it is.
- **Equate** (`F6`, then `R`): copy the grading of one point to another.

## Not ready yet

The other line, piece, grading and measuring tools are in their places but answer "not ready yet".

A pattern that did not start as an `.MDL` (new, or from a DXF) can only be saved as `.mdro`. New sheets of an opened model, new layers and
new sheet names do not fit in the `.MDL` yet; Modaros tells you when it leaves something out.

Models with pieces, grain lines or quantities made in Modaros have not been opened in Modaris yet. Seam allowances cannot be set on
patterns from a DXF.

## How well it matches Modaris

We exported eight models, and changed copies of six of them, from Modaris V8R1 and compared the outline of every piece
in every size. Unchanged models matched within 0.6 mm. Changed models matched within 1.1 mm, except next to a very
sharp bend in a line that has a parallel copy (up to 2.4 mm in one test). Look at every size before you cut.

Cut lines were compared on 83 pieces in two sizes each: 145 of 166 matched within 0.4 mm. Most others differed by up
to 4 mm at a corner. Pleats are drawn open in the cut line, as in Modaris (three pieces compared, within 3 mm).
Seam allowances changed in Modaros were opened in Modaris V8R1 in six models, and Modaris used the new widths.

Newer versions of Modaris (seen with V8R1) save `.MDL` files in a protected form that Modaros and Domino do not open.

After opening a model, Modaros lists anything in it that is not shown.
