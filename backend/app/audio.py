"""Check the device's WAV and make the WAV of a reply."""

import io
import math
import struct
import wave
from functools import cache

SAMPLE_RATE = 16_000
MAX_SAMPLES = 240_000
MAX_WAV_BYTES = 44 + MAX_SAMPLES * 2

# PCM, mono, 16,000 Hz, 32,000 bytes per second, 2 bytes per sample, 16 bit.
_FORMAT = struct.pack("<HHIIHH", 1, 1, SAMPLE_RATE, SAMPLE_RATE * 2, 2, 16)

_NOTE_SAMPLES = SAMPLE_RATE // 5
_FADE_SAMPLES = SAMPLE_RATE // 100
_PEAK = 32767 * 10 ** (-12 / 20)
_MELODIES = {
    "none": (523, 659, 587, 784, 659),
    "show_qr": (523, 659, 784, 1047, 784, 1047),
    "return_idle": (784, 659, 587, 523),
    "tell_time": (659, 523, 659, 523, 784),
    "dance": (523, 784, 659, 880, 784, 988, 880, 1047),
    "sleep": (659, 587, 523, 440, 392),
    "wake": (392, 523, 659, 784, 1047),
}


def is_voice_wav(data: bytes) -> bool:
    return voice_in(data) is not None


def is_voice(samples: bytes) -> bool:
    return len(samples) % 2 == 0 and 1 <= len(samples) // 2 <= MAX_SAMPLES


def voice_in(data: bytes) -> bytes | None:
    """The samples, only from the WAV described in docs/PROTOCOL.md with exact sizes."""
    if len(data) < 12 or data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        return None
    if struct.unpack_from("<I", data, 4)[0] != len(data) - 8:
        return None

    has_format = False
    position = 12
    while position + 8 <= len(data):
        name, size = struct.unpack_from("<4sI", data, position)
        start = position + 8
        if name == b"data":
            # The sound must be the last chunk, so nothing can hide behind it.
            is_good = (
                has_format
                and start + size == len(data)
                and size % 2 == 0
                and 1 <= size // 2 <= MAX_SAMPLES
            )
            return data[start:] if is_good else None
        if name == b"fmt ":
            if has_format or data[start : start + size] != _FORMAT:
                return None
            has_format = True
        # RIFF chunks with an odd size have one padding byte.
        position = start + size + size % 2
    return None


@cache
def melody(action: str) -> bytes:
    """Return the samples of a short tune for one allowlisted action."""
    samples = []
    for frequency in _MELODIES[action]:
        for i in range(_NOTE_SAMPLES):
            # Every note starts and ends at zero, otherwise it would click.
            fade = min(1, i / _FADE_SAMPLES, (_NOTE_SAMPLES - 1 - i) / _FADE_SAMPLES)
            angle = 2 * math.pi * frequency * i / SAMPLE_RATE
            samples.append(round(_PEAK * fade * math.sin(angle)))

    return struct.pack(f"<{len(samples)}h", *samples)


def pcm(samples) -> bytes:
    """Pack an array of samples from -1 to 1."""
    return (samples.clip(-1, 1) * 32767).astype("<i2").tobytes()


def sentence(sound: bytes) -> bytes:
    """One part of a reply in version 3: the number of samples, and the samples.

    Without samples it means the end.
    """
    return struct.pack("<I", len(sound) // 2) + sound


def wav(sound: bytes) -> bytes:
    output = io.BytesIO()
    with wave.open(output, "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(SAMPLE_RATE)
        file.writeframes(sound)
    return output.getvalue()
