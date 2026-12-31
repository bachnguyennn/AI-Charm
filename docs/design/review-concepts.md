# Concept review

One reviewer. Frame n is time n / 20 s; GIFs merge identical frames,
so late GIF indexes are up to 5 lower. Fixes are untested.

## 1. Blind reading

16 of 18 recognized, 11 without hesitation. Generous: I knew the six moods and
columns repeat.

- **Wrong:** C Idle read as smug, C Thinking as skeptical.
- **Hesitant:** Listening in A (worried?), B (startled?), C (neutral?); B Speaking
  (laughing?); C Speaking (smug).

Gut reaction: A is polite but generic. B is warm and instantly clear, slightly
sticker-like. C has attitude, the wrong kind.

## 2. Scores

| | A Minimal | B Playful | C Sleepy |
|---|---|---|---|
| Friendliness | 7: kind, reserved | 9: warm at once | 5: unimpressed lids |
| Readability | 7: small differences | 8: Speaking near Happy | 5: two misread |
| Originality | 5: closest to BMO, small dark dots on mint | 6: eyes leave BMO, wide smile returns; stock kawaii Happy | 7: own eyes, near a smirk emoji |
| Simplicity | 9: fewest signals | 8: constant highlights | 7: eye type changes |
| Real size | 6: flat bottoms fade | 9: clear at 60 px | 6: lids smudge |
| **Total / 50** | **34** | **40** | **30** |

B has the largest shapes: 1.7 times the feature area of A or C at Idle, 2.1 at Happy.

## 3. Problems in still images

| | Where | Seen | Fix in `proportions` |
|---|---|---|---|
| P1 | C Idle, Thinking, Speaking | Flat sloping lids look smug | bend -3 to -1.5, high 24 to 28 |
| P1 | B Idle / Listening | Eyes differ by 6 px, both have highlights; only the mouth says "microphone on" | high 42 to 38 in Idle, Thinking, Speaking; Listening 40 x 50 |
| P1 | B Idle | Wide even smile on mint recalls BMO | wide 82 to 68, smile 20 to 15 |
| P2 | B Speaking | Fully open, it is Happy's laugh | wide 66 to 54, open 28 to 18 |
| P2 | A Idle, Speaking | Eyes become dots at real size | wide 28 to 34; Listening 38 x 38 |
| P2 | All Listening | Tiny flat mouth looks worried | B: wide 36, smile 9; A, C: smile 6 |
| P3 | B Thinking | Right eye looks mis-sized | odd 8 to 5 |

No clipping or seams seen.

## 4. Motion problems

- **P1, all, 100-320:** no blink for 11 s; Tick stares. Every expression change replans
  the blink. Keep `blink_at`, except after Sleeping.
- **P1, all, 321-325:** the screen darkens in about 0.2 s, like a power cut. Give `night`
  its own 0.8 s blend.
- **P2, all, 257-273:** the mouth stays shut 0.85 s while speaking; A looks idle. In
  `talk`, raise 0.7 to 0.9.
- **P2, B, 282:** eyes become sharp shark fins (A mildly). Limit bend to 0.3 x height
  above 24 px, released smoothly by 13 px.
- **P2, all, 285-320:** Happy freezes; B's laugh looks like a mask. Add the promised
  overshoot (8%), then ease `open` from 32 to 12 after 1 s.
- **P2, all, 0-68:** only breathing, eyes and mouth moving as one plate. Move the mouth
  half as far; start A's `glance_every` at 2.5 s.
- **P2, all, 110-165:** a loud voice adds only 4-5 px (0.6 mm) to the eyes.
  `VOICE_GROWTH` 0.12 to 0.20.
- **P2, C, 102 and 173:** eyes pass through plain ovals. Finish bend in the first 40%.
- **P3, A 324, C 325:** cheeks shrink to specks. Draw none below blush 0.25.
- **P3, C, 83, 91:** closed lids slant sadly. Scale `tilt` in `close`.

## 5. Recommendation

**B Playful**, with P1 fixes: the friendliest, and the clearest at real size. Risk:
too excited for a calm companion.

Borrow A's smaller resting smile and long pauses, and C's slow breathing (5 s).

The owner decides. A monitor cannot prove LCD color, brightness, viewing angle, tearing
or 60 fps smoothness. Check sleep contrast and blush there.

## Lead's note: what changed after this review

The scores above are for the renders before these fixes; the reviewer has not scored again.

- Fixed: every P1, B Speaking and Thinking, A's eyes (32 x 30, Listening 37 x 38), the
  Listening mouths, blink tilt, the mostly shut speaking mouth, and voice growth.
- Open until a concept is chosen: the frozen Happy, eyes and mouth moving as one plate,
  C passing through ovals, and cheeks shrinking to specks.
