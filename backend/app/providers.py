"""Choose who hears, thinks and speaks. Every part can be exchanged on its own.

The environment decides:

    BMO_EARS, BMO_MIND   local, cloudflare, or cloudflare,local: the next one is asked
                         when the one before it fails
    BMO_MOUTH            local
    BMO_MODELS           folder with the local models
    BMO_VOICE            name from VOICES in app/ai.py
    BMO_THREADS          threads for the local models
    BMO_STATE            folder for what survives a restart. For Cloudflare it needs a file
                         ledger.json that starts as {}, or
    BMO_D1               ID of a Cloudflare D1 database for it
    BMO_TALK_KEY         keeps the talk, encrypted, for BMO_TALK_MINUTES
    BMO_DAILY_NEURONS    most use of Cloudflare per day (UTC)
    CLOUDFLARE_ACCOUNT_ID, CLOUDFLARE_API_TOKEN
"""

import threading
import time
from collections.abc import Callable, Mapping
from pathlib import Path

from .ai import VOICES, Companion, Ears, Mouth, ask_ollama
from .cloudflare import Api, D1Store, WorkersAi
from .state import (
    Awake,
    Budget,
    Cancelled,
    FileStore,
    Store,
    TalkBox,
    stop_if_cancelled,
)

# Cloudflare itself refuses after 10,000. This leaves room for counting mistakes.
DAILY_NEURONS = 9_000
# About 20 questions. What is left of a block after a restart is lost.
NEURON_BLOCK = 250
TALK_MINUTES = 30
# Azure gives 180,000 per month. The rest is for starting and stopping, which the
# server cannot count itself.
MONTHLY_VCPU_SECONDS = 140_000


def first_working(parts: list[tuple[str, Callable]]) -> Callable:
    """Ask the next provider when one fails."""

    def work(value):
        for name, part in parts[:-1]:
            try:
                return part(value)
            except Cancelled:
                raise
            except Exception as error:
                print(f"{name} failed, trying the next: {type(error).__name__}", flush=True)
                stop_if_cancelled()
        return parts[-1][1](value)

    return work


def clear(store: Store) -> None:
    while True:
        try:
            return store.clear()
        except Exception as error:
            print(f"The old talk is not deleted yet: {type(error).__name__}", flush=True)
            time.sleep(60)


def names_in(settings: Mapping[str, str], setting: str, known: set[str]) -> list[str]:
    names = settings.get(setting, "local").split(",")
    if not set(names) <= known or len(set(names)) != len(names):
        raise RuntimeError(f"{setting} can only be a list of {', '.join(sorted(known))}")
    if "local" in names[:-1]:
        # Otherwise a local failure would quietly send the voice to somebody else.
        raise RuntimeError(f"{setting}: local must come last")
    return names


def limit_in(settings: Mapping[str, str], setting: str, most: float) -> float:
    limit = float(settings.get(setting, most))
    if not 0 < limit <= most:
        raise RuntimeError(f"{setting} can be lowered, but not above {most}")
    return limit


def api_in(settings: Mapping[str, str]) -> Api:
    return Api(
        settings.get("CLOUDFLARE_ACCOUNT_ID", ""), settings.get("CLOUDFLARE_API_TOKEN", "")
    )


def store_in(settings: Mapping[str, str]) -> Store:
    if settings.get("BMO_D1"):
        return D1Store(api_in(settings), settings["BMO_D1"])
    folder = Path(settings.get("BMO_STATE", ""))
    if not settings.get("BMO_STATE") or not folder.is_dir():
        raise RuntimeError("BMO_STATE must be a folder, or BMO_D1 a database")
    return FileStore(folder)


def awake_in(
    settings: Mapping[str, str], store: Store, stop: Callable[[], None]
) -> Awake:
    most = limit_in(settings, "BMO_MONTHLY_VCPU_SECONDS", MONTHLY_VCPU_SECONDS)
    processors = float(settings["BMO_PROCESSORS"])
    return Awake(Budget(store, "vcpu_seconds", "%Y-%m", most, 0), processors, stop)


def companion_from(settings: Mapping[str, str], store: Store) -> Companion:
    ears = names_in(settings, "BMO_EARS", {"local", "cloudflare"})
    mind = names_in(settings, "BMO_MIND", {"local", "cloudflare"})
    names_in(settings, "BMO_MOUTH", {"local"})
    voice = settings.get("BMO_VOICE", "robot")
    if voice not in VOICES:
        raise RuntimeError(f"BMO_VOICE must be one of {', '.join(VOICES)}")
    models, threads = Path(settings["BMO_MODELS"]), int(settings.get("BMO_THREADS", "4"))

    hearing, thinking = {}, {"local": ask_ollama}
    if "cloudflare" in ears + mind:
        most = limit_in(settings, "BMO_DAILY_NEURONS", DAILY_NEURONS)
        neurons = Budget(store, "neurons", "%Y-%m-%d", most, NEURON_BLOCK)
        cloudflare = WorkersAi(api_in(settings), neurons)
        hearing["cloudflare"] = cloudflare.hear
        thinking["cloudflare"] = cloudflare.think
    if "local" in ears:
        hearing["local"] = Ears(models, threads).hear
    mouth = Mouth(models, VOICES[voice], threads)

    box = None
    minutes = int(settings.get("BMO_TALK_MINUTES", TALK_MINUTES))
    if settings.get("BMO_TALK_KEY") and minutes > 0:
        box = TalkBox(store, settings["BMO_TALK_KEY"], minutes * 60)
    else:
        # Switched off also means that nothing from before stays.
        threading.Thread(target=clear, args=[store], daemon=True).start()
    return Companion(
        first_working([(name, hearing[name]) for name in ears]),
        first_working([(name, thinking[name]) for name in mind]),
        mouth.say,
        box,
    )
