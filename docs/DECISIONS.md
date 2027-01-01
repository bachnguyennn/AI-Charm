# Project decisions

## Desktop rendering

- Keep `minifb` and the existing `u32` framebuffer for the desktop prototype.
- The background is one flat color, so old parts of the face are cleared without
  a saved copy. Moving pixels is most of the frame time on the board, so only the
  changed parts are redrawn and sent.
- An expression is a row of numbers, not a picture. Any two can be blended, and a
  new one costs no memory for frames.
- Keep primitive drawing in Rust so rendering behavior can be unit tested
  independently of a window.

## State and animation

- Keep application state separate from animation state. Blinking changes eye
  openness; it does not create a new application state.
- `Animator` accepts caller-provided `Duration` values. The desktop uses
  `Instant`, while tests advance time deterministically without sleeping.
- A second light in Tick's eyes means that the microphone is on. It follows the
  microphone at once, without the easing of an expression change.

- A page shows the same face at 55% of its size, drawn with the same code through a scaled
  canvas. Its letters are round strokes like the mouth, not a font from a library.
- Only the digits that change are drawn, and the area around them is sent. A second costs less
  than the large face, but several new digits at once or another page cost one longer frame,
  and two when the sleep color is still on the screen.
- The clock has one fixed time zone with its daylight saving rule. The board has a chip that
  could keep the time without power, but that needs a battery.

## Backend

- Use a standalone FastAPI mock with no API keys or provider calls for offline
  development.
- Do not claim mock transcription or synthesis is real speech processing.
- Keep model-proposed actions restricted to a server-defined allowlist.

## Hardware

- Do not add GPIO definitions or drivers for a component until its wiring is
  confirmed against official hardware documentation, as was done for the LCD.
- Keep firmware in `firmware/` as a separate Cargo project. It includes the
  renderer modules from `src/` by path, so both targets draw the same pixels.
- The microphone runs only while a finger holds the screen, and never while Tick
  speaks. One recording of at most 15 seconds stays in PSRAM until it was played and
  is then erased, like the DMA buffers. Only measurements are logged, never samples.
- The mouth is worked out from the samples that leave the speaker at that moment, so
  it cannot drift away from the sound.
- Playback uses one gain for the whole recording instead of changing it all the time,
  so it adds no pumping. The limits follow the measured noise of the room. There is no
  noise gate, because no measurement or listening test has shown a need for one.
- A gap in the sound stops playback and shows the worried face. Starting again in the
  middle would click.
- `Recording` and `Playback` only know samples in memory. Speech from an AI can later
  use the same player without a change to the driver or the mouth.
- No battery pin is used until the board revision and a battery have been checked.
- Shared renderer modules use `core` and `libm` instead of `std`.

## Network

- The network has its own core. The picture and the sound need attention every 17 ms, and
  one encryption step takes longer than that.
- One buffer of 480,000 bytes serves the recording and then the reply. Only the first core
  uses it. The network gets copies of 32 ms through a channel.
- The recording is sent while somebody speaks. On the board, connecting and sending after the
  finger took 1 to 3 seconds of every answer. But nothing leaves before there is a voice.
- A lost request for an address is repeated after 1 second. The library waits 10, and that
  was most of the time to join a network.
- HTTPS with mbedTLS. Tick trusts one certificate authority, made on the developer's
  computer, and checks the name and the dates. Without the time from a time server nothing
  is trusted. There is no way to switch any of this off. `embedded-tls` was rejected: it
  does not check that a signing certificate is allowed to sign.
- Time servers are not authenticated. Somebody who controls the network could make Tick
  accept an expired certificate of the right authority, but not one of another. A time
  before the build is refused, and after a failed date check Tick asks again.
- Nothing is repeated by itself. A repeated question could do something twice.
- A normal build never repeats a recording, not even without a network, so that nobody can
  take it for an answer. It does not even build without a configured backend.
  `--features echo` builds the old offline version.
- If the touch sensor stops answering during a recording, the recording is thrown away.
  Nobody knows then whether the finger let go on purpose.
- Setup needs somebody who holds the device: double tap, then hold the code for
  two seconds. Any other touch closes a code when the finger lifts, because people swipe, hold,
  and tap fast to get rid of it. The network's
  password and the page's address are random, new every time, and only on the screen. The
  page is not encrypted itself; the network's password protects it. It closes after five
  minutes, a touch, 30 wrong requests, or success.
- **Saved Wi-Fi passwords and the device credential can be read from the flash by anybody
  who has the board and a USB cable.** Preventing that needs flash encryption, which burns
  eFuses and cannot be undone, so it is not used. After a loss: change the Wi-Fi password
  and run `backend/dev_setup.py --force`, which makes the old credential useless.
- The settings use the last 8 KB of the `nvs` partition, two copies with a checksum, so that
  a power cut while saving keeps the old ones.

## Real answers

- All models run on the developer's computer, so speech stays in the home network, costs
  nothing, and needs no account. The price: that computer must be on. Outdoors needs
  another way, which is milestone M4.
- Gemma 4 12B was chosen over Qwen 3.5 9B with the same eleven questions. Qwen failed
  "double that" and added more text. Gemma's median was 0.6 s and Qwen's 0.75 s.
- sherpa-onnx stays at 1.13.8. Version 2.0 has no eSpeak NG, so it silently leaves out words
  that are not in its list, such as "apps" and every number in digits. eSpeak NG has the
  GPLv3: fine on one's own computer, to be checked before giving the backend to others.
- Parakeet TDT 0.6B v2 is from NVIDIA, CC BY 4.0. Kokoro 82M is Apache 2.0.
- The voice is original: the stock Kokoro speaker `af_sky`, 1.25 times higher, with a 6 ms
  echo that sounds electronic. The owner chose it from three on the device. It does not
  imitate the performer of any character.
- The language model only talks. Actions come from fixed rules, and only when the whole
  sentence is a command, so neither a wrong answer nor "I had a hard time" can do anything.
- The last eight messages are kept for 30 minutes, so that "double that" works, also after
  a restart. They are only stored as encrypted text. On the home computer the key lies in
  the same folder, so there it only protects a copied file. "Forget our talk" deletes them.
  Sound is never stored, and nothing said is logged, only how long every step took. Messages that the speech
  library prints itself are thrown away, because some of them repeat the text.

## Cloud server

A staging server runs. Plan, limits, and measurements are in [DEPLOYMENT.md](DEPLOYMENT.md).

- Hearing, thinking, and speaking are three functions, and `app/providers.py` picks who does
  each. A provider in the cloud can fall back to the local one, never the other way
  round: a local failure must not send the voice to somebody else.
- Sentences are streamed, words are not. The language model needs well under a second for its
  two sentences, but the voice needs most of the time.
- The reply is sent in pieces through a channel and copied by the first core. Sharing the
  memory would save the copy but needs unsafe code, and the copy is small: 32 KB per second
  of sound.
- A late sentence makes a silent pause. Stopping the speaker in between could click.
- A sentence starts when half a second of it is there, because waiting for the whole one cost
  1.1 to 1.9 seconds on the board. After a gap inside a sentence BMO waits for its end, so a
  slow network makes one pause and not many.
- Counters are taken from the store in blocks of 250 neurons. Asking the store before every step
  would make every answer slower. What is left of a block after a restart is lost, so
  the count can only be too high.
- The server in the cloud is woken when the microphone starts, not by every touch: looking
  at the QR code should not use free time. Failed checks stop after three.
- Kokoro is not quantized. It would save memory but be slower.

## Desktop and tools

- The desktop simulator must remain independently buildable without the ESP32
  toolchain.
