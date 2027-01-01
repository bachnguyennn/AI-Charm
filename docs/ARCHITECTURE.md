# Architecture

The current application is a single Rust binary with modules kept separate
for progressive reuse. `minifb` and the Python backend are desktop-only.

```text
main.rs (--terminal selects the retained terminal path)
  `- simulator.rs
       |- geometry.rs       circular display mask
       |- motion.rs         time and input to one Face per frame
       |- painter.rs        redraws only what changed
       |- face.rs           13 expressions as numbers, eyes, mouth, cheeks
       |- raster.rs         one smooth fill for every shape
       |- qr.rs             offline portfolio QR generation and rendering
       `- event.rs + state.rs   simulator state transitions
  studio.rs                 expression preview (--faces) and export (--export)
  event.rs + state.rs + display.rs
       terminal path selected with --terminal

backend/
  FastAPI mock, independent from the desktop program

firmware/
  first core:  main.rs   touch, picture, microphone, speaker, 60 times per second
                 |  ^
      Question   v  |  Answer            (net.rs: channels)
  second core: net.rs    joins networks, checks the backend
                 |- backend.rs   HTTPS, docs/PROTOCOL.md
                 |- portal.rs    Tick's own network and the setup page
                 `- store.rs     saved networks in flash
```

## One voice turn

1. A finger holds the screen. `main.rs` gives the network a new turn number, and
   `backend.rs` connects while the person speaks.
2. As soon as there is a voice, `main.rs` copies the recording to the network in small
   pieces. It remembers how much is sent, so a slow network only delays the rest. Silence is
   never sent.
3. The finger lets go. If nobody spoke, the turn is cancelled. Otherwise the last piece and an
   end follow. If the connection failed meanwhile, everything is sent again once.
4. `backend.rs` checks every header of the reply. Its sound follows in small pieces, and
   `main.rs` puts them in the place of the recording, but only if it still waits for that
   turn number and the reply is not too old. `Playback` starts with half a second of a
   sentence and is silent when more is late.
5. A tap cancels: the state changes at once, the connection is closed, and whatever still
   arrives is thrown away.

A problem shows a worried face, and below it what is missing: `NO WIFI`, `NO SERVER`, or
`NO ANSWER`. It never plays the recording.

## Rendering flow

1. `state::expression` picks the expression for the current state and quiet time.
2. `Animator::update` turns the time, expression, voice, and gaze into one `Face`,
   a small struct of numbers.
3. `Painter::draw` clears the old parts to the flat background, draws the new
   ones, and returns the changed areas. The sleep color moves over the screen in
   rows, because repainting everything at once is too slow on the board.
4. The simulator copies the frame, hides the corners, and submits it to minifb.
   The firmware sends only the changed areas to the panel.
5. The QR code is drawn over the background once when `ShowingQR` begins.

There is one 360 x 360 `u32` frame of 518,400 bytes, plus the simulator's masked
copy. Nothing is allocated per frame.

## Module responsibilities

- `main.rs`: module declarations; currently launches the graphical simulator.
- `simulator.rs`: window lifecycle, render loop, keyboard
  and mouse controls, state shortcuts, and title-based debug status.
- `geometry.rs`: 360 x 360 circular-display point test.
- `face.rs`: colors, the proportions of every expression, and drawing one face.
- `motion.rs`: expression changes, blinks, glances, breathing, and voice reaction.
  Callers provide elapsed `Duration`, which makes tests deterministic.
- `painter.rs`: remembers what is on the canvas, clears and redraws the moving
  parts, and returns the areas to send to the panel.
- `raster.rs`: `Canvas::fill_between`, which fills between two curves.
- `lettering.rs`: capital letters and digits made of round strokes, and the texts of a page.
- `clock.rs`: the local time, the study timer, and which page is shown.
- `studio.rs`: developer preview and picture export.
- `qr.rs`: offline QR encoder, quiet-zone renderer, and portfolio URL setting.
- `audio.rs`: loudness, noise floor, and voice level for the firmware; built here
  only for tests.
- `voice.rs`: one recording in memory, its playback, and the mouth that follows it; for
  the firmware, built here only for tests.
- `gesture.rs`: tap, double-tap, swipe, and hold detection for the firmware; built here only for tests.
- `event.rs`, `state.rs`, `display.rs`: shared event enum, state transitions,
  and terminal display path.
- `protocol.rs`: request and reply headers, and time servers; for the firmware, built
  here only for tests.
- `setup.rs`: saved networks, the setup page, and its requests; also only for the firmware.
- `character.rs`, `expression.rs`, `eyes.rs`, `animation.rs`, `sprite.rs`: the
  previous clock theme. Nothing uses it; only its tests are built.
- `backend/`: Python API with deterministic mock responses, bounded audio
  handling, and a device credential. The board uses version 2 over HTTPS.

## Boundaries

The simulator currently communicates state and debug information in its
window title and face. The backend is not part of the simulator's runtime dependency.
Hardware drivers and networking live in `firmware/`. The desktop program never uses the
network. There are no cloud services.
