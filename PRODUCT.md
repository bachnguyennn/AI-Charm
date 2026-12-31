# Product

<!-- impeccable:product-schema 1 -->

Written from the owner's redesign brief of 2026-12-31. Facts marked (inferred)
were not stated and need confirmation.

## Platform

Embedded device, not web. Impeccable's web detector does not apply.

## Stack

Rust. Firmware is `no_std` on an ESP32-S3; a desktop simulator shares the renderer.

## Users

The owner and the people they meet, looking at a wearable charm from an arm's
length or closer (inferred).

## Product Purpose

Tick is a friendly wearable electronic companion. People hold the screen to talk
to it and double tap to see a portfolio QR code. Success is that people
understand its mood without any text.

## Capabilities and Constraints

- 360 x 360 round LCD, about 47 mm across. The whole display is the face.
- Push-to-talk microphone, touch, QR code. Working and must be preserved.
- Audio is never recorded, saved, or sent. Wi-Fi is off.
- Speaker, AI responses, and battery control do not exist yet.
- 60 fps, 16.67 ms per frame.

## Brand Commitments

- Name: Tick.
- Friendly, innocent, curious, warm, calm, playful, slightly imperfect, minimal.
- Original character. Retro cartoon companions such as BMO are a reference for
  warmth and simplicity only; their artwork, exact proportions, and animation
  must not be reproduced.

## Product Principles

1. The face is the interface: no text, icons, or status decorations.
2. Every expression is recognizable without a label.
3. Calm by default. Movement means something.
4. The listening state is always clear, because it means the microphone is on.
