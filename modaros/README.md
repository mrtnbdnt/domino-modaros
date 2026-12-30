# Modaros

Pattern making for garments, with the screen layout of Modaris V8R1 in a glass look. It is installed
together with Domino-Marker Making.

## What works

- Open Modaris models (`.MDL`) and DXF-AAMA/ASTM patterns, and save them as Modaros patterns (`.mdro`).
  The file you opened is never changed.
- Sheets: new, copy, delete, rename, arrange, next, previous, show only some.
- Zoom with the mouse wheel, `>`, `<`, or a box (`Enter`). Hold the middle button to move around.
- Show or hide curve points, notches, title blocks, the grid and the scale. Lengths in mm, cm or inches.
- Undo with `Ctrl+Z`. If the program or the computer stops, your work is offered again at the next start.
- **Reshape** (`F3`, then `r`): drag a point, or click it and type the X and Y distance. Lines, notches and
  pieces linked to the point follow. Points that Modaros works out from others say why they cannot be moved.
- Redo with `Ctrl+Y`.
- **Insert Point** (`F3`, then `Alt+7`): click on a line to add a point.
- **Deletion** (`F3`, then `Del`): click a point, a notch or a line to delete it. Modaros says so when something
  else still needs it.
- **Straight** (`F1`, then `0`): click the two ends of a line. Click a point to join the line to it.
- **Curve** (`F1`, then `Shift+S`): click the points, then double-click or press Enter to finish. Esc drops the curve.
- **Notch** (`F2`, then `c`): click on a line. The notch points into the piece.
- **Nest** (`F9`): all sizes on top of each other, or one of them.
- **Control** (`Ctrl+G`), then click a point: a table of how far it moves in each size. Type new numbers and press
  Apply. The base size stays as it is.
- **Equate** (`F6`, then `R`): copy the grading of one point to another.

## Not ready yet

The other line, piece, grading and measuring tools are in their places but answer "not ready
yet". Saving as `.MDL` is built but switched off until files changed by Modaros have been tested in
Modaris, so keep Modaris for finished work. The `.MDL` you open is never changed.

Newer versions of Modaris (seen with V8R1) save `.MDL` files in a protected form that Modaros and Domino do not open.

After opening a model, Modaros lists anything in it that is not shown.
