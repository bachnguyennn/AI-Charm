---
name: embedded-character-animation
description: How to animate Tick's face without blocking, repeating, or missing frames. Use when writing or reviewing blinking, gaze, breathing, expression blending, voice reaction, or any timing code in this repository.
---

# Embedded character animation

`src/motion.rs` turns time and input into one `Face` per frame. It never draws,
sleeps, or reads a clock.

## Rules

1. **Time comes in as a `Duration`.** Same seed, same times, same faces. Never
   count frames: 30 and 60 fps must look the same at the same moment.
2. **Compute from start times.** Store when something began and work out where it
   is now. Adding a step per frame drifts. Smoothing must use elapsed time.
3. **Always interruptible.** A new expression starts from the face on screen now,
   not from the last target. No jumps, no queue.
4. **Late frames are normal.** A 75 ms gap, or a jump of minutes, must not panic,
   loop for long, or replay missed blinks.
5. **Layers add up.** Expression, then breathing, gaze, voice, and blink last.
   Each layer works alone, so eyes and mouth stay independent.

## Timing

| Motion | Time | Curve |
|---|---|---|
| Blink | 90-180 ms, closing faster than opening | ease out, ease in |
| Between blinks | 3-7 s, random | |
| Double blink | about 1 in 6, gap 120-250 ms | |
| Glance | every 2-8 s, moves in 80-150 ms, then holds | ease out |
| Breathing | 3-5 s per cycle, 2-3 px | smooth wave |
| Expression change | 120-300 ms | ease in and out |
| Voice | fast up, slow down | |

Eyes jump and then rest. Slow sliding eyes look robotic. The mouth may start
30-60 ms after the eyes.

## Natural, not random

- Randomness is bounded and seeded. Keep separate timers so motions do not line up.
- Never repeat the same glance twice in a row. Return to center often.
- Rest is part of the performance. At most one small surprise in 20 seconds.
- Blink before big expression changes, not in the middle of a word.
- Sleeping: no blinks or glances, only slow breathing.

## Listening

It means the microphone is on, so it must differ from idle even in silence. Voice
grows the eyes slightly and lifts the face a few pixels. No added symbols.

## On the chip

`f32` only, and a cheap wave instead of `sinf`. Fast moves enlarge the dirty area:
stay within the limits in `docs/design/performance.md`.

## Check

Test repeatability, interruption halfway, long gaps, ranges, and 30 against
60 fps. Then watch a recording: tests cannot tell whether it feels alive.
