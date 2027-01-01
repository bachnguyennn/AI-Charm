"""What must survive a restart: counters of free services, and the talk, encrypted."""

import contextvars
import json
import os
import threading
import time
from collections.abc import Callable
from pathlib import Path
from typing import Protocol


class OutOfQuota(Exception):
    """A free service has nothing left."""


class UnknownQuota(Exception):
    """Nobody knows how much a free service has left, so nothing is used."""


class Cancelled(Exception):
    """Nobody waits for the answer any more."""


# Set by the turn that is running, so that a provider does not need to know about turns.
is_cancelled: contextvars.ContextVar[Callable[[], bool]] = contextvars.ContextVar(
    "is_cancelled", default=lambda: False
)


def stop_if_cancelled() -> None:
    """Call it right before anything is sent to somebody else."""
    if is_cancelled.get()():
        raise Cancelled


class Store(Protocol):
    """Something that keeps a few small values. Errors mean that nobody knows them."""

    def take(self, service: str, period: str, amount: float, most: float) -> bool:
        """Add to a counter in one step, or refuse when it would pass `most`."""

    def save(self, data: bytes) -> None: ...

    def load(self) -> bytes | None: ...

    def clear(self) -> None: ...


class FileStore:
    """Keeps everything in a folder of this computer."""

    # shortcut: a lock in one process, use `D1Store` before running two servers.

    def __init__(self, folder: Path) -> None:
        self.ledger, self.talk = folder / "ledger.json", folder / "talk.bin"
        self.lock = threading.Lock()

    def take(self, service: str, period: str, amount: float, most: float) -> bool:
        with self.lock:
            # Without the file nobody knows what was used. Start with `{}`.
            ledger = json.loads(self.ledger.read_bytes())
            last, used = ledger.get(service, (period, 0.0))
            # A counter from the future, or below zero, is damaged.
            is_good = type(used) in (int, float) and 0 <= used < float("inf")
            if not is_good or len(last) != len(period) or last > period:
                raise ValueError("damaged counter")
            used = (used if last == period else 0.0) + amount
            if used > most:
                return False
            ledger[service] = [period, used]
            _write(self.ledger, json.dumps(ledger).encode())
            return True

    def save(self, data: bytes) -> None:
        _write(self.talk, data)

    def load(self) -> bytes | None:
        try:
            return self.talk.read_bytes()
        except FileNotFoundError:
            return None

    def clear(self) -> None:
        self.talk.unlink(missing_ok=True)
        self.talk.with_suffix(".new").unlink(missing_ok=True)


def _write(path: Path, data: bytes) -> None:
    """Replace the whole file, so that a crash leaves the old one or the new one."""
    new = path.with_suffix(".new")
    with open(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "wb") as file:
        file.write(data)
        file.flush()
        os.fsync(file.fileno())
    os.replace(new, path)


class Budget:
    """Counts the use of one free service and refuses before the limit.

    It takes a block from the store before anything is used, and then spends the block
    here, because asking the store takes time. So a crash can only count too much.
    """

    # A host can freeze a server and wake a copy of it much later. Its old block may be
    # spent already.
    BLOCK_SECONDS = 600

    def __init__(
        self,
        store: Store,
        service: str,
        period: str,
        most: float,
        block: float,
        clock: Callable[[], float] = time.time,
    ) -> None:
        """`period` is for `strftime`, such as %Y-%m-%d for a limit per day (UTC)."""
        self.store, self.service, self.format = store, service, period
        self.most, self.block, self.clock = most, block, clock
        self.period, self.left, self.taken_at = "", 0.0, 0.0
        self.is_empty = False
        self.lock = threading.Lock()

    def _now(self) -> str:
        return time.strftime(self.format, time.gmtime(self.clock()))

    def _refresh(self) -> None:
        period = self._now()
        if period != self.period:
            self.period, self.left, self.is_empty = period, 0.0, False
        if not 0 <= self.clock() - self.taken_at < self.BLOCK_SECONDS:
            self.left = min(self.left, 0.0)

    def _take(self, amount: float, most: float | None = None) -> bool:
        try:
            most = self.most if most is None else most
            is_taken = self.store.take(self.service, self.period, amount, most)
        except Exception as error:
            # Nobody knows what is left, so nothing is used.
            print(f"The counter failed: {type(error).__name__}", flush=True)
            raise UnknownQuota(self.service) from None
        if is_taken:
            self.left += amount
            self.taken_at = self.clock()
        return is_taken

    def reserve(self, worst: float) -> str:
        """Count the worst case, or refuse. Returns the period for `settle`."""
        with self.lock:
            while True:
                self._refresh()
                if self.is_empty:
                    raise OutOfQuota(self.service)
                missing = worst - self.left
                # Near the limit a whole block may not fit any more, but this may.
                if missing > 0 and not self._take(max(self.block, missing)):
                    if not self._take(missing):
                        raise OutOfQuota(self.service)
                # Again if midnight came while the store answered.
                if self.period == self._now():
                    break
            self.left -= worst
            return self.period

    def settle(self, period: str, unused: float) -> None:
        """Give back what a reservation did not need. Below zero it was too small."""
        with self.lock:
            # After midnight the reservation is gone together with its day.
            if period == self.period:
                self.left += unused
                # A restart must not forget what was used beyond the reservation, so this
                # is counted also above the limit.
                if self.left < 0:
                    self._take(-self.left, 1e12)

    def exhaust(self) -> None:
        """The service itself says that nothing is left."""
        with self.lock:
            self._refresh()
            self.is_empty = True


class Awake:
    """Counts the time that this server runs, because its free time is limited.

    `stop` is called when nothing is left. To refuse requests is not enough: a server that
    strangers keep awake costs time too.
    """

    STEP = 60
    # Time to ask the store before the counted time is over.
    AHEAD = 15
    # So long, and until the next try, the server may run uncounted. It is short, because a restart
    # forgets this time.
    BLIND = 30

    def __init__(
        self,
        budget: Budget,
        processors: float,
        stop: Callable[[], None] = lambda: None,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self.budget, self.processors, self.stop = budget, processors, stop
        # One more minute for what happened before this line.
        self.clock, self.counted_until = clock, clock() - self.STEP
        self.blind_since = clock()

    def is_open(self) -> bool:
        return self.clock() < self.counted_until

    def count(self) -> None:
        """Count another minute before it is used, and everything that was not counted."""
        now = self.clock()
        until = max(self.counted_until, now) + self.STEP
        try:
            self.budget.reserve(self.processors * (until - self.counted_until))
            self.counted_until = self.blind_since = until
        except UnknownQuota:
            # The counter can take a while to fail.
            if self.clock() > self.blind_since + self.BLIND:
                self.stop()
        except OutOfQuota:
            self.stop()

    def start(self) -> None:
        def run() -> None:
            while True:
                left = self.counted_until - self.AHEAD - self.clock()
                # Also a pause between tries when the counter does not answer.
                time.sleep(max(left, 5))
                self.count()

        self.count()
        threading.Thread(target=run, daemon=True).start()


class TalkBox:
    """The last sentences, only as encrypted text, and only for a short time."""

    def __init__(self, store: Store, key: str, seconds: int) -> None:
        from cryptography.fernet import Fernet

        self.store, self.seconds, self.box = store, seconds, Fernet(key)

    def save(self, talk: list[dict]) -> None:
        self.store.save(self.box.encrypt(json.dumps(talk).encode()))

    def load(self) -> tuple[list[dict], float]:
        """The talk, and the Unix time of its end. Deletes what is old or damaged."""
        from cryptography.fernet import InvalidToken

        data = self.store.load()
        if data is None:
            return [], 0
        try:
            talk = json.loads(self.box.decrypt(data))
            ends = self.box.extract_timestamp(data) + self.seconds
            if time.time() < ends:
                return talk, ends
        except (InvalidToken, ValueError):
            pass
        self.store.clear()
        return [], 0

    def clear(self) -> None:
        self.store.clear()
