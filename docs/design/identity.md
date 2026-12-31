# Who Tick is

Tick is small, warm and curious. It is calm when left alone and gives you its full
attention when you hold it. It is slightly lopsided and does not mind.

## Three traits every concept keeps

1. **Eyes with one flat side.** Never plain ovals. A flat bottom (a gumdrop) means
   awake; a flatter top means drowsy. This is only `bend`: about `height / 4`
   flattens the bottom of an elliptical eye, and a negative value flattens the top.
2. **A small, thick, lopsided mouth, tucked close under the eyes.** At rest it is
   narrower than the gap between the eyes, 2-4 px right of center, with the right
   corner 2-4 px higher. Stroke 9 px.
3. **Tick levels when it listens.** At rest the right eye sits 2-3 px higher. While
   the microphone is on, the eyes level and grow, the mouth centers, and the eyes
   catch the light. No other state is level and wide-eyed.

**Why this is not BMO.** BMO has small black ovals and a wide, thin, even smile far
below them. Tick has flat-sided dark green eyes, a short thick crooked mouth close to
them, and a lean that disappears on listening. The mint is still close to BMO's, so
the shapes must do the work. If the eyes render as ovals, the design has failed.

**Extra shape: one highlight per eye.** An 8 px dot, up and left of the eye center.
Strength is `((height - 28) / 6)` limited to 0-1, using the shorter eye so both match.
It needs no new field. It marks attention and stops large eyes looking empty.

# Palette

Computed, not measured. The real LCD must confirm every value.

| Pair | Contrast | After RGB565 |
|---|---|---|
| Features on background | 8.53 | 8.46 |
| Features on sleep background | 3.89 | 3.90 |
| Brief's blush on background / sleep | 1.37 / 1.60 | 1.39 / 1.56 |
| New blush on background / sleep | 1.65 / 1.32 | 1.66 / 1.31 |
| Mouth inside on background / sleep | 5.84 / 2.67 | 5.71 / 2.63 |
| Tongue on background / sleep | 1.44 / 1.53 | 1.43 / 1.52 |
| Highlight on background / sleep | 1.22 / 2.68 | 1.23 / 2.67 |
| Mouth inside on features | 1.46 | 1.48 |
| Tongue on mouth inside | 4.07 | 4.00 |
| Highlight on features | 10.42 | 10.40 |

Features pass the 3:1 guideline for graphics on both backgrounds.

| Role | Start with | RGB565 shows | Note |
|---|---|---|---|
| Background | `#A3E6C1` | `#A5E7BD` | keep |
| Features | `#173B37` | `#183C39` | keep |
| Blush | `#EC8F88` | `#EF8E8C` | was `#F2A69C` |
| Mouth inside | `#713F48` | `#73414A` | keep |
| Tongue | `#F59D9E` | `#F79E9C` | keep |
| Sleep background | `#609D89` | `#639E8C` | keep |
| Highlight | `#D5F5D9` | `#D6F7D6` | keep |

Rounding changes are too small to notice (OKLab difference under 0.9 on a 0-100
scale). These values are rounded; cutting off low bits gives slightly different ones.

**Color vision.** I simulated complete red, green and blue deficiency. Feature
contrast stays at 8.5-8.6 and 3.8-4.0. Blush is the weak point: with green deficiency
its difference from the background falls from 17.8 to 7.2. The new blush keeps 12.1,
which is the reason for the change. Blush still never carries meaning alone.

**Blush rules.** Hold it at 0 or at 0.7 and above, since weaker blush turns gray on
mint. Use none on the sleep background, where the new color nearly vanishes with red
deficiency.

# Three concepts

This is the starting brief. After rendering and the review in `review-concepts.md`,
several numbers changed: the current ones are the table `proportions` in `src/face.rs`.

Idle numbers. Separation is between eye centers. Add the lean to them.

| | A Minimal | B Playful | C Sleepy |
|---|---|---|---|
| Eye separation, y | 116, 164 | 132, 158 | 124, 168 |
| Eye width x height | 28 x 28 | 34 x 42 | 34 x 24 |
| Eye bend | 7 | 10.5 | -4 |
| Outer ends lower by | 0 | 0 | 5 |
| Mouth width, y | 54, 204 | 82, 208 | 52, 206 |
| Smile, mouth tilt | 10, -4 | 20, -4 | 9, -2 |
| Background | `#A3E6C1` | `#A3E6C1` | `#98D4B8` |

Some values leave the brief's ranges: larger eyes show the flat side, and narrower
mouths avoid the BMO smile. Listening, Thinking and Sleeping mouths are 26-44 px wide.

## A Minimal: a quiet friend who notices everything

Moves rarely and precisely. Changes take about 200 ms, with long rests.

- **Idle:** content, small gumdrops, small crooked smile.
- **Happy:** eyes become arches (34 x 11, bend 14), wider smile, blush 0.7.
- **Listening:** level 32 x 34 eyes, highlights appear, tiny centered mouth.
- **Thinking:** eyes 10 px right and 9 up, right eye 5 px taller, mouth 12 px left.
- **Speaking:** idle eyes, small opening up to 16 px.
- **Sleeping:** eyes 32 x 9, bend -8, tiny smile, sleep background.

## B Playful: a delighted friend who cannot hide it

Quick: changes take 120-160 ms, with a small overshoot when happy. Highlights always on.

- **Idle:** bright, tall gumdrops, broad smile.
- **Happy:** big arches (42 x 13, bend 18), open laugh 88 wide and 32 deep, blush 1.0.
- **Listening:** level 38 x 48 eyes. The big smile shrinks to 30 px: "go on".
- **Thinking:** eyes 12 px right and 10 up, right eye 8 px taller, mouth 16 px left.
- **Speaking:** lively mouth, opening up to 28 px, no blush.
- **Sleeping:** eyes 38 x 10, bend -11, still smiling (44 wide).

## C Sleepy: a cozy friend, just up from a nap

Changes take about 300 ms, breathing 5 s, blinks 180 ms. Listening still arrives within
150 ms, because it shows the microphone is on. The background is calmer by the owner's
definition; on it features keep 7.25 contrast and the new blush 1.41.

- **Idle:** heavy lids, outer ends low, soft smile. Relaxed, not bored.
- **Happy:** low arches (36 x 12, bend 9), closed smile, blush 0.7.
- **Listening:** lids lift to 34 x 34 with highlights. The largest change of the three.
- **Thinking:** eyes drift 9 px right and 6 up, lids stay low, mouth 9 px left.
- **Speaking:** small murmur, opening up to 12 px.
- **Sleeping:** eyes 38 x 9, bend -6, 6 px lower than idle, darker background.

# I reject a render if

- Someone says "that's BMO", or the eyes look like plain ovals at 180 px.
- Two concepts cannot be told apart from Idle alone at 180 px.
- Listening could be mistaken for Idle in a still image.
- C looks smug, bored or sad. Reduce the flat top first, then the mouth tilt.
- C Idle and C Sleeping look alike without the background color.
- The lean looks like a mistake, or passes 4 px outside Thinking.
- An open mouth is a sharp V, shows teeth, or touches an eye or the blush.
- Blush looks gray or dirty, or a highlight appears in only one eye.
- A blink passes through a happy arch. Shrink `bend` along with `height`.
- Any text, symbol, outline, limb or clock part appears.
