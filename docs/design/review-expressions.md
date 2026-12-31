# Expression review, pass 2

One reviewer, on the 16:25 export. The code has changed since: a round Surprised mouth, and
a microphone light that switches at once. Frame = seconds x 20 (C conversation, M moods).
**Tested** = rendered in a copy, key frames viewed.

## 1. Blind reading

10 of 13 recognized. Three only loosely: Curious ("hm?"), Listening ("attentive or fond"),
Disconnected ("blank, a bit lost"). Curious and Thinking are the closest pair; Sleepy could
be smug. My instructions had named most moods.

## 2. Problems

| | Expression | Seen | Fix |
|---|---|---|---|
| P1 | Listening | Second light is 6 px (0.8 mm) in silence, too faint | `SPARK_SIZE` 6 to 9, `VOICE_SPARK` 0.8 to 0.4. Tested |
| P2 | Sleepy | Flat lids and a crooked smile look smug | droop 2 to 5, smile 7 to 4, tilt -3 to -1. Tested: drowsy, slightly sad |
| P2 | Sleepy | Two quick blinks (M283-292) look alert | Own `BLINK_TIME` 0.35-0.5, no doubles |
| P2 | Curious, Thinking | Same taller right eye and small smile on the left | Thinking: mouth wide 38 to 30, smile 6 to 0. Curious: odd 10 to 6. Tested |
| P2 | Idle | Almost a still picture | `BREATH` 1.25 to 2.5, `GLANCE_EVERY` 3-7 to 2-5 |
| P2 | Surprised | Mouth is a square cup (M122-152) | Already fixed in the code: clean round "o". Export again |
| P3 | Excited | Whole face hops as one plate (M0-40) | Lift the mouth half as far |
| P3 | Happy, Excited | Cheeks shrink to specks (C301, C333, M43-44) | Draw none below blush 0.25 |
| P3 | Sleeping | Lid edge is a hard straight line | Bow it about 24 px if the chip allows |

## 3. Motion

- **Transitions:** no pops. Two odd single frames: plain oval eyes
  (M262), short bones (M312).
- **Blinks:** good. They close in one frame and never pass through a smile (C81-83, C88-90,
  C167-169).
- **Happy:** the overshoot (C303) and softening laugh (C321-330) work.
- **Stillness:** Idle never glances in 5 s, then 2 s. Breathing moves the eyes 2.5 px in
  total; for 22 frames (C15-36) nothing visibly changes.
- **Speaking:** nearly shut for 0.8 s (C257-273), like a pause.
- **Sleep lid (M311-326):** clean, no leftovers. It reads as a window blind, not
  an eyelid: the eyes shut by M313, the edge reaches them at M317. Acceptable.
- **Uncanny:** nothing.

Waking up is in neither video, so the rising lid is unreviewed.

## 4. Is listening unmistakable?

**Not yet.** It is clearly not Idle: level eyes 50 px high instead of 38, and a mouth half as
wide, within 0.15 s. With a voice it convinces: eyes grow to 59 px, the light to about 11 px
(C127-131).

In silence (C106-126) it is only a quiet, friendly face, and the microphone is still on. The
P1 fix makes both lights visible at real size. A stranger will still see attention, not
"microphone"; that meaning must be learned.

The light is also hidden in eyes under 30 px high (Happy, Sleepy, Sleeping, Disconnected, Confused).
Never keep the microphone on there.

## 5. Verdict

**Ready for hardware after the P1 fix**, two constants. Do Sleepy and Thinking too.

A monitor cannot prove LCD color, brightness, viewing angle, tearing or 60 fps smoothness.
On the board, first check the second light at arm's length, contrast on the sleep color, and
tearing at the lid's edge.

## Lead's note: what changed after this review

- Fixed: the microphone light (9 px, always fully visible, switches at once), Sleepy,
  Curious, Thinking, and Surprised. Tick breathes more (2 px) and glances more often.
- Different from the advice: a sleepy blink takes 0.17-0.18 s, because the owner's
  brief limits blinks to 0.18 s.
