# Frame time budget

Limits for the redesigned face on the board. **M** is measured, **E** is an
estimate. Sections 1 to 7 were written before the redesign ran on the board.

**Measured on the board, 2026-12-31**, all at 60 fps:

| Case | Frame work |
|---|---|
| Idle | 6.0 ms average, 6.9 ms longest |
| Falling asleep | 6.8 ms longest |
| Sleeping | 5.3 ms average |
| Happy for 1.5 s after the start | 14.6 ms longest, about 14 ms average (calculated) |
| QR code in and out | 33 ms once each (was 67 and 64 ms) |

Happy is the most expensive face so far, with 2 ms to spare: its arched eyes need
the most arithmetic. Measure Excited before using it.

## 1. Cost model

| Step | Cost | Source |
|---|---|---|
| Touch read | 776 us per frame | M |
| Copy the saved background | 161 ns per px, about 115 with the 64-byte cache line | M, E |
| Clear to a color | 80 ns per px | E: a copy without reading the source |
| Draw | 130 ns per painted px | E: 1401 us for about 10,800 painted px |
| LCD | 291 ns per px, about 275 with the 64-byte cache line | M, E |
| LCD strip | 30 us each | E: three SPI transfers |
| Audio | 220 us, at most 450 | M |

100 ns of the LCD cost is the wire: 16 bits over 4 lines at 40 MHz. The rest is
reading PSRAM and converting colors.

| Check | Model | Measured |
|---|---|---|
| Old area, 32-byte line | 13.6 ms | 13.5 ms |
| Old area, 64-byte line | 12.0 ms | 12.0 ms (fitted) |
| Leave QR, 64-byte line | 62.5 ms | 63.5 ms |

Leaving QR is the independent check: its full-screen copy and send were not used to
fit the model. After the cache change only the sum of copy and LCD, 390 ns, is
supported; the split is a guess.

## 2. Predictions

Rectangles have a 1 px margin for smooth edges. The mouth is open, the worst case.

| Case | Rectangles | Dirty px | Frame (E) |
|---|---|---|---|
| Rest, all but the cheeks redrawn | Eyes 26x36, mouth 97x47 | 6,431 | 4.1 ms |
| Change, all parts move 8 px both ways | Eyes 34x44, mouth 105x55, cheeks 40x26 each | 10,847 | 5.9 ms |
| Listening, same movement | Same | 10,847 | 6.3 ms |

If no number in the face changed, skip the frame's drawing: it then costs 0.8 ms.

## 3. Limits for designers

- **At most 25,000 dirty px per frame**, old and new positions together. That is
  19% of the screen, about today's area, and should take 12 ms. The model allows
  32,000 px with 1.5 ms to spare, but do not use that before a measurement.
- **Three to five rectangles**: each eye, the mouth, each cheek. Leave out
  parts that did not change.
- Merge two rectangles only if that adds fewer than about 85 px (E).
- Clear all rectangles, then draw, then send. A part that overlaps another part's
  cleared rectangle must be cleared and redrawn too.
- `lcd.rs` sends strips of 40 rows, so up to 40 rows is one strip.
- **Round outward to whole pixels, clamp to the screen, skip empty rectangles.**
  `lcd.rs` does not check: a negative or empty range breaks it.
- **Even coordinates are probably not needed.** Waveshare's driver does not round,
  and our current area is 197 px wide. An odd left or top edge is untested.

## 4. Sleep background

Blending the whole background, as `night` suggests, costs about 48 ms per frame:
20 fps for the whole transition.

**Recommendation: a curtain.** Rows above `night * 360` use the sleep color and the
rest use the normal one. Each frame repaints only the rows the edge crossed.

- 15 rows per frame takes 0.4 s in total and adds 1.9 ms: about 8 ms per frame (E).
- Never move more than 40 rows per frame (11 ms, E), even after a late frame.
- Redraw all face parts during the sweep. A part crossed by the edge is cleared
  with both colors.
- Waking runs it backward, so it can be interrupted.
- Fallback: keep one background color, at no cost.

## 5. QR transition

`main.rs` copies the whole background, draws the code, and sends all 129,600 px.
With the 32-byte cache line: touch 0.8 + copy 20.8 + QR 14.5 + LCD 37.7 = 74 ms,
close to the 75 ms. The board log after the cache change shows 66.7 ms. The QR time
is derived from that log, not measured on its own.

**Smallest fix:** the code is a 246x246 square that covers the current expression
area. On entry, skip the copy and send only that square: about 32 ms (E). On exit,
clear the square, draw the face, and send the square once: about 24 ms (E). This
works only if the new face stays inside x and y 57 to 303. Low priority:
the picture is still, so late frames are hard to notice.

## 6. Tearing

A small risk. Sending takes about 0.4 ms for an eye and 1.6 ms for the
mouth (E). If the panel refreshes that part meanwhile, one refresh shows a step of
at most the movement in that frame. The panel's refresh rate is unknown; if it is
close to 60 Hz, the step could stay in one place for many frames.

Do nothing now, except to send all rectangles together after drawing. If tearing is
visible, the panel's timing signal on GPIO18 is the fix.

## 7. Measurements after approval

The 5-second log already shows average and longest frame work, frame count, and
stack. About 301 frames per 5.01 s means 60 fps. The microphone log shows audio time.

1. Rest for 10 s. Expect about 4 ms.
2. Every expression change. Longest frame below 15.1 ms.
3. Hold and speak for 10 s. Same limit, no dropped audio.
4. Sleep and wake, then QR in and out, each in its own 5-second window, because
   the log keeps only the longest frame.
5. By eye: leftover pixels, odd edges, and tearing (slow-motion phone video).

The log has no time per step. Add that only if a total is more than 20% above its
prediction.
