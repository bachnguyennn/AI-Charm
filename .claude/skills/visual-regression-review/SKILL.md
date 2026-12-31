---
name: visual-regression-review
description: How to capture and judge real renders of Tick's face. Use before approving, committing, or flashing any visual change, and when comparing expressions, concepts, or simulator and board.
---

# Visual regression review

Only real renders count. Passing tests or compiling code is not visual evidence.

## Capture

```powershell
cargo run -- --export target/faces      # every expression
uv run tools/contact_sheet.py target/faces docs/design/sheets
```

Images come from the same drawing code as the firmware. Never edit or redraw one.
To judge motion, look at the exported frames in order, not one still.

## Review in three passes

1. **Identity:** friendly, original, right proportions.
2. **Expression and movement:** each mood named without its label; timing natural.
3. **Polish:** clipping, jagged edges, stray pixels, consistency, speed.

Look at three sizes: 360 px, enlarged 2x or more for edges, and about 180 px for
the real screen.

## Look for

- Features cut by the round edge or by their own shape
- Seams, notches, or sharp corners where curves meet
- Leftover pixels: draw A, then B, and compare with B drawn alone
- Edge pixels with a color from neither shape
- Pairs that look alike; one expression that belongs to another character
- Blends that pass through an ugly or wrong mood
- Colors that merge after rounding to RGB565

## Report

For each finding: image, place, what is wrong, why it matters, and a suggested
change. Order by severity: P0 broken, P1 wrong mood or identity, P2 rough, P3
taste. Say what already works. The reviewer does not edit code and does not hear
the designer's reasons first.

## Limits

A monitor is not the LCD. Color, brightness, viewing angle, tearing, and speed are
only proven on the board, by the owner. Say so in every report.
