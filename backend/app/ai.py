"""Real answers. Nothing said is logged, and sound is never stored."""

import json
import os
import re
import sys
import threading
import time
import urllib.request
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from functools import cache
from pathlib import Path

import numpy as np

from .audio import MAX_SAMPLES, SAMPLE_RATE
from .state import OutOfQuota, TalkBox, is_cancelled, stop_if_cancelled

# Only this computer. Speech and answers must not go anywhere else.
OLLAMA_CHAT = "http://127.0.0.1:11434/api/chat"
LANGUAGE_MODEL = "gemma4:12b"
LANGUAGE_SECONDS = 20
# Follow-up questions work, but an old talk is forgotten.
MEMORY_SECONDS = 300
MEMORY_MESSAGES = 8
LOOK_AGAIN_SECONDS = 60

PERSONALITY = """You are BMO, your owner's pocket companion, a small device with a face, \
a microphone and a speaker. Be friendly, curious and concise. Everything you write is \
spoken aloud: plain spoken English, no lists, no markdown, no emoji. Answer the question \
in your first sentence and stop when it is answered: no filler, no praise, no offer to \
help. Use one or two short sentences, at most 30 words. Call your owner Boss only now and \
then. When someone is upset or needs serious help, be calm and direct. Never invent a \
memory, a sensor reading, a live fact or a successful action.

You know a lot about the world: science, history, places, famous people, words and how \
things work. Answer such questions directly from what you know, even if you said before that \
you could not, and say so if you are unsure. You have no live data: only when the answer \
depends on today, such as the weather, the news, prices, scores or a flight, say that you \
cannot check it yet. You cannot send messages, read mail, set timers or do anything outside \
this talk; say so only when asked for it. Use what was said in this talk. If something from \
before is missing, say that you do not remember it. Say nothing about the owner's mail, \
calendar or private life."""

NOT_HEARD = "Sorry, I didn't catch that."
TOO_LONG = "That answer is too long for me to say. Can you ask for a smaller part?"
NOTHING_LEFT = "I have used up my thinking for today. Let's talk again tomorrow, Boss."
FORGOTTEN = "Okay, I forgot our talk."


@dataclass(frozen=True)
class Voice:
    """An original voice: a stock Kokoro speaker, made smaller and a little electronic."""

    speaker: int
    pitch: float
    buzz: float


VOICES = {
    "plain": Voice(speaker=3, pitch=1.0, buzz=0.0),
    "bright": Voice(speaker=3, pitch=1.14, buzz=0.2),
    "gadget": Voice(speaker=4, pitch=1.2, buzz=0.45),
    "robot": Voice(speaker=10, pitch=1.25, buzz=0.55),
}
_BUZZ_DELAY = SAMPLE_RATE * 6 // 1000
_LOUDNESS = 0.09
_LOUDEST = 0.7

_COMMANDS = {
    "show_qr": r"(show|open|display)( me)?( my| your| the)?"
    r" (website|site|portfolio|q ?r|code|q ?r code|portfolio (q ?r )?code)",
    "tell_time": r"what time is it|what s the time|what is the time|tell me the time",
    "dance": r"dance|do a dance|dance for me",
    "sleep": r"go to sleep|sleep",
    "return_idle": r"stop|cancel|never ?mind",
    # Done here, so the device only hears about "none".
    "forget": r"(forget|delete|erase) (this|that|it|everything|our (talk|conversation|chat)"
    r"|this (talk|conversation|chat)|what (i|we) (just )?said)",
}
_NAME = r"(b ?m ?o|beemo|bemo|bimo|beamo)"
_BEFORE = rf"((hey|hi|hello|ok|okay) )?({_NAME} )?((please|can you|could you|will you) )*"
_AFTER = rf"( (please|now|again|right now|for me|{_NAME}))*"


class AiError(Exception):
    """A part failed. Never carries what was said."""


@dataclass
class Turn:
    action: str
    emotion: str
    # The question and the answer, to remember. Only there after the last sentence.
    talk: list[dict] | None = None


def command_in(text: str) -> str:
    """The action when the whole sentence is a command, so talking about sleep is not one."""
    words = " ".join(re.findall(r"\w+", text.casefold()))
    for action, phrases in _COMMANDS.items():
        if re.fullmatch(f"{_BEFORE}({phrases}){_AFTER}", words):
            return action
    return "none"


def spoken_time(now: time.struct_time) -> str:
    hour = now.tm_hour % 12 or 12
    if now.tm_min == 0:
        return f"It's {hour} o'clock."
    return f"It's {hour}:{now.tm_min:02} {'AM' if now.tm_hour < 12 else 'PM'}."


def sentences_of(text: str, is_cut: bool = False) -> list[str]:
    """Split an answer and drop what should not be spoken, like an unfinished end."""
    text = " ".join(re.sub(r"[*_`#]", "", text).split())
    sentences = re.split(r"(?<=[.!?])\s+", text)
    if is_cut and not sentences[-1].endswith((".", "!", "?")):
        sentences.pop()
    return [sentence for sentence in sentences if re.search(r"\w", sentence)]


def to_device_rate(sound: np.ndarray, rate: int) -> np.ndarray:
    """Resample through the spectrum, which also removes what 16 kHz cannot carry."""
    size = round(len(sound) * SAMPLE_RATE / rate)
    spectrum = np.fft.rfft(sound)[: size // 2 + 1]
    return (np.fft.irfft(spectrum, size) * (size / len(sound))).astype(np.float32)


def in_character(sound: np.ndarray, buzz: float) -> np.ndarray:
    """Add a very short echo, which sounds electronic, and make all voices equally loud."""
    if buzz:
        silence = np.zeros(_BUZZ_DELAY, np.float32)
        sound = np.append(sound, silence) + buzz * np.append(silence, sound)
    loudness, peak = np.sqrt(np.mean(sound**2)), np.abs(sound).max()
    if peak == 0:
        return sound
    return (sound * min(_LOUDNESS / loudness, _LOUDEST / peak)).astype(np.float32)


def ask_ollama(messages: list[dict]) -> tuple[str, bool]:
    """Return the answer and whether it was cut off."""
    body = {
        "model": LANGUAGE_MODEL,
        "messages": messages,
        "stream": False,
        "think": False,
        "keep_alive": "30m",
        "options": {"num_ctx": 4096, "num_predict": 120, "temperature": 0.4},
    }
    request = urllib.request.Request(
        OLLAMA_CHAT, json.dumps(body).encode(), {"Content-Type": "application/json"}
    )
    # Without this, a proxy from the environment would see the talk.
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(request, timeout=LANGUAGE_SECONDS) as response:
        answer = json.load(response)
    return answer["message"]["content"], answer.get("done_reason") == "length"


@cache  # twice would silence Python too
def silence_native_logs() -> None:
    """Hide what libraries print themselves: some failures repeat the whole text.

    Python keeps its own way to the same place. Must run before the library is loaded.
    """
    sys.stderr.flush()
    sys.stderr = os.fdopen(os.dup(2), "w", buffering=1, encoding="utf-8", errors="replace")
    nowhere = os.open(os.devnull, os.O_WRONLY)
    os.dup2(nowhere, 2)
    os.close(nowhere)


class Ears:
    """Speech to text with Parakeet, on the processor."""

    def __init__(self, models: Path, threads: int = 4) -> None:
        silence_native_logs()
        import sherpa_onnx

        ears = models / "parakeet"
        self.model = sherpa_onnx.OfflineRecognizer.from_transducer(
            encoder=str(ears / "encoder.int8.onnx"),
            decoder=str(ears / "decoder.int8.onnx"),
            joiner=str(ears / "joiner.int8.onnx"),
            tokens=str(ears / "tokens.txt"),
            num_threads=threads,
            model_type="nemo_transducer",
        )

    def hear(self, samples: np.ndarray) -> str:
        stream = self.model.create_stream()
        stream.accept_waveform(SAMPLE_RATE, samples)
        self.model.decode_stream(stream)
        return stream.result.text.strip()


class Mouth:
    """Text to speech with Kokoro, on the processor."""

    def __init__(self, models: Path, voice: Voice, threads: int = 4) -> None:
        silence_native_logs()
        import sherpa_onnx

        mouth = models / "kokoro"
        self.voice = voice
        self.model = sherpa_onnx.OfflineTts(
            sherpa_onnx.OfflineTtsConfig(
                model=sherpa_onnx.OfflineTtsModelConfig(
                    kokoro=sherpa_onnx.OfflineTtsKokoroModelConfig(
                        model=str(mouth / "model.onnx"),
                        voices=str(mouth / "voices.bin"),
                        tokens=str(mouth / "tokens.txt"),
                        data_dir=str(mouth / "espeak-ng-data"),
                        # Instead of a word list, which leaves out and logs other words.
                        lang="en-us",
                    ),
                    num_threads=threads,
                )
            )
        )

    def say(self, text: str) -> np.ndarray:
        voice = self.voice
        # Spoken slower and then played faster: higher, but not hurried.
        sound = self.model.generate(text, sid=voice.speaker, speed=1 / voice.pitch)
        if not len(sound.samples):
            raise ValueError("no sound")
        samples = np.array(sound.samples, np.float32)
        return in_character(to_device_rate(samples, sound.sample_rate * voice.pitch), voice.buzz)


class Companion:
    """One talk with one device. Keeps the last few sentences for a short time.

    `hear`, `think` and `say` can come from any provider, see `app/providers.py`.
    """

    def __init__(
        self,
        hear: Callable[[np.ndarray], str],
        think: Callable[[list[dict]], tuple[str, bool]],
        say: Callable[[str], np.ndarray],
        box: TalkBox | None = None,
    ) -> None:
        self.hear, self.think, self.say, self.box = hear, think, say, box
        self.talk: list[dict] = []
        # Unix times of the end of the talk, and of the last look into the box.
        self.talk_ends, self.looked_at = 0.0, 0.0
        self.timer: threading.Timer | None = None
        self.lock = threading.Lock()
        if box:
            # Also deletes an old talk, without waiting for the first question.
            first_look = threading.Timer(0, self.recall)
            first_look.daemon = True
            first_look.start()

    def recall(self) -> list[dict]:
        """The talk so far, also from before a restart."""
        with self.lock:
            now = time.time()
            if now >= self.talk_ends:
                self.talk = []
            # Another server, or this one before it was frozen, may know something newer.
            if self.box and not 0 <= now - self.looked_at < LOOK_AGAIN_SECONDS:
                self._look(now)
            return self.talk

    def _look(self, now: float) -> None:
        """Read the stored talk, which also deletes it if it is old."""
        again = None
        try:
            self.talk, self.talk_ends = self.box.load()
        except Exception as error:
            print(f"No stored talk: {type(error).__name__}", flush=True)
            again = LOOK_AGAIN_SECONDS
        self._looked(now, again)

    def _looked(self, now: float, again: float | None = None) -> None:
        self.looked_at = now
        if self.timer:
            self.timer.cancel()
        wait = max(self.talk_ends - now, 0) if self.talk else again
        if wait is not None:
            self.timer = threading.Timer(wait, self._expire)
            self.timer.daemon = True
            self.timer.start()

    def remember(self, turn: Turn) -> None:
        """Only for a reply that is really sent, so a cancelled one is forgotten."""
        if turn.talk is None:
            return
        with self.lock:
            now = time.time()
            # The talk before can have ended while the answer was made.
            before = self.talk if now < self.talk_ends else []
            self.talk = [*before, *turn.talk][-MEMORY_MESSAGES:]
            self.talk_ends = now + (self.box.seconds if self.box else MEMORY_SECONDS)
            if self.box:
                try:
                    self.box.save(self.talk)
                except Exception as error:
                    print(f"The talk was not stored: {type(error).__name__}", flush=True)
            self._looked(now)

    def _expire(self) -> None:
        with self.lock:
            now = time.time()
            # A new sentence can have come just before.
            if now < self.talk_ends:
                return
            self.talk = []
            if self.box:
                self._look(now)

    def forget(self) -> None:
        with self.lock:
            # To wait for the lock can take a while.
            stop_if_cancelled()
            self.talk, self.talk_ends = [], 0.0
            if self.box:
                self.box.clear()

    def answer(
        self, sound: bytes, cancelled: threading.Event
    ) -> Iterator[Turn | np.ndarray]:
        """Turn 16 bit samples into what to do, and then the sound of each sentence.

        Stops between two steps when cancelled. One call at a time.
        """
        steps = {}
        is_cancelled.set(cancelled.is_set)
        try:
            yield from self._answer(sound, cancelled, steps)
        except AiError:
            raise
        except Exception as error:
            # Only the kind: the text of an error could repeat what was said.
            print(f"AI turn failed: {type(error).__name__}", flush=True)
            raise AiError from None
        finally:
            print("AI turn:", ", ".join(f"{k} {v} ms" for k, v in steps.items()), flush=True)

    def _answer(
        self, sound: bytes, cancelled: threading.Event, steps: dict
    ) -> Iterator[Turn | np.ndarray]:
        def step(name, work, *values):
            if cancelled.is_set():
                raise AiError
            start = time.perf_counter()
            result = work(*values)
            steps[name] = round((time.perf_counter() - start) * 1000)
            if cancelled.is_set():
                raise AiError
            return result

        samples = np.frombuffer(sound, "<i2").astype(np.float32) / 32768
        turn, talk = Turn("none", "neutral"), None
        try:
            text = step("hear", self.hear, samples)
            action = command_in(text)
            if not text:
                sentences = [NOT_HEARD]
            elif action == "forget":
                step("forget", self.forget)
                sentences = [FORGOTTEN]
            elif action == "show_qr":
                sentences, turn.emotion = ["Here is your website, Boss!"], "happy"
            elif action == "tell_time":
                sentences = [spoken_time(time.localtime())]
            elif action == "dance":
                sentences = ["I can't dance yet, but I am practicing."]
                turn.emotion = "happy"
            elif action == "sleep":
                sentences = ["Good night, Boss."]
            elif action == "return_idle":
                sentences = []
            else:
                talk = step("recall", self.recall)
                question = {"role": "user", "content": text}
                system = {"role": "system", "content": PERSONALITY}
                answer, is_cut = step("think", self.think, [system, *talk, question])
                if not answer.strip():
                    raise AiError
                sentences = sentences_of(answer, is_cut) or [TOO_LONG]
            if action != "forget":
                turn.action = action
        except OutOfQuota:
            print("AI turn: no free use left", flush=True)
            sentences, talk, turn.emotion = [NOTHING_LEFT], None, "worried"
        yield turn
        said = []
        for sentence, part in self._speak(sentences, step):
            said.append(sentence)
            yield part
        if cancelled.is_set():
            raise AiError
        if talk is not None:
            reply = {"role": "assistant", "content": " ".join(said)}
            turn.talk = [question, reply]

    def _speak(
        self, sentences: list[str], step: Callable
    ) -> Iterator[tuple[str, np.ndarray]]:
        """Say whole sentences as long as they fit."""
        size = 0
        for number, sentence in enumerate(sentences, 1):
            part = step(f"say {number}", self.say, sentence)
            size += len(part)
            if size > MAX_SAMPLES:
                if number == 1:
                    part = step("say", self.say, TOO_LONG)
                    if len(part) > MAX_SAMPLES:
                        raise AiError
                    yield TOO_LONG, part
                return
            yield sentence, part
