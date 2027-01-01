"""Providers, counters and the stored talk. Nothing leaves this computer."""

import io
import json
import sqlite3
import threading
import time
import urllib.error

import numpy as np
import pytest
from cryptography.fernet import Fernet

from app.ai import FORGOTTEN, NOTHING_LEFT, AiError, Companion
from app.cloudflare import Api, D1Store, WorkersAi
from app.providers import companion_from, first_working, limit_in, names_in, store_in
from app.state import (
    Awake,
    Budget,
    Cancelled,
    FileStore,
    OutOfQuota,
    TalkBox,
    UnknownQuota,
    is_cancelled,
)
from tests.fake_cloudflare import ACCOUNT, ANSWER, DATABASE, HEARD, TOKEN, FakeCloudflare

DAY = "%Y-%m-%d"
SECOND = np.full(16_000, 0.1, np.float32)


@pytest.fixture
def cloud():
    with FakeCloudflare() as server:
        yield server


def api(cloud, token=TOKEN):
    return Api(ACCOUNT, token, cloud.api)


@pytest.fixture(params=["file", "d1"])
def store(request, tmp_path, cloud):
    (tmp_path / "ledger.json").write_text("{}")
    return FileStore(tmp_path) if request.param == "file" else D1Store(api(cloud), DATABASE)


class Clock:
    def __init__(self, now=1_800_000_000.0):
        self.now = now

    def __call__(self):
        return self.now


def test_a_counter_never_passes_its_limit(store):
    assert store.take("a", "1", 9.5, 10) and not store.take("a", "1", 0.6, 10)
    assert store.take("a", "1", 0.5, 10) and not store.take("a", "1", 0.1, 10)
    # Text would be compared wrongly here: "100" is less than "9".
    assert not store.take("b", "1", 100, 9) and store.take("b", "1", 9, 100)
    assert store.take("a", "2", 10, 10)


def test_many_at_once_cannot_take_more_than_there_is(store):
    taken = []
    work = lambda: taken.append(store.take("a", "1", 1, 7))
    threads = [threading.Thread(target=work) for _ in range(20)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    assert sorted(taken) == [False] * 13 + [True] * 7


def test_a_budget_counts_the_worst_case_first_and_renews_every_day(store):
    clock = Clock()
    budget = Budget(store, "neurons", DAY, 100, 30, clock)
    period = budget.reserve(25)
    budget.settle(period, 20)
    budget.reserve(25)  # from the same block
    assert budget.left == 0
    # A restart loses the rest of a block but never gives anything back.
    budget = Budget(store, "neurons", DAY, 100, 30, clock)
    budget.reserve(1)
    assert budget.left == 29
    budget.reserve(40)
    with pytest.raises(OutOfQuota):
        budget.reserve(60)
    clock.now += 86_400
    budget.settle(period, 50)  # of yesterday
    budget.reserve(60)
    assert budget.left == 0


def test_an_old_block_is_not_trusted(store):
    clock = Clock()
    budget = Budget(store, "neurons", DAY, 50, 20, clock)
    budget.reserve(1)
    clock.now += 601
    budget.reserve(1)
    clock.now -= 300  # a clock that went back is not trusted either
    with pytest.raises(OutOfQuota):
        budget.reserve(11)


def test_an_unknown_counter_refuses(tmp_path, cloud):
    (tmp_path / "ledger.json").write_text('{"neurons": ["')
    broken = FileStore(tmp_path)
    remote = D1Store(api(cloud), DATABASE)
    cloud.failures["d1"] = (500, {})
    for store in (broken, remote, FileStore(tmp_path / "missing")):
        with pytest.raises(UnknownQuota):
            Budget(store, "neurons", DAY, 100, 30).reserve(1)
    bad = {"a": ["1", float("nan")], "b": ["1", -5], "c": ["1", "2"], "d": ["", 1], "e": ["2", 1]}
    (tmp_path / "ledger.json").write_text(json.dumps(bad))
    for service in bad:
        with pytest.raises(ValueError):
            broken.take(service, "1", 10, 10)
    cloud.failures.clear()
    for value in ("-5", "'broken'", "NULL"):
        with pytest.raises(sqlite3.IntegrityError):
            cloud.database.execute(f"INSERT INTO ledger VALUES ('a', '1', {value})")
    cloud.database.execute("DROP TABLE ledger")
    with pytest.raises(UnknownQuota):
        Budget(remote, "neurons", DAY, 100, 30).reserve(1)


def test_midnight_during_a_reservation_counts_for_the_new_day(store):
    clock, asked = Clock(1_800_057_599), []
    budget = Budget(store, "neurons", DAY, 100, 30, clock)
    take = store.take

    def slow(*values):
        asked.append(values[1])
        clock.now += 1
        return take(*values)

    store.take = slow
    assert budget.reserve(10) == asked[1] > asked[0] and len(asked) == 2


def test_more_use_than_reserved_survives_a_restart(store):
    clock = Clock()
    budget = Budget(store, "neurons", DAY, 100, 0, clock)
    budget.settle(budget.reserve(90), -5)
    with pytest.raises(OutOfQuota):
        Budget(store, "neurons", DAY, 100, 0, clock).reserve(6)
    budget.settle(budget.reserve(1), -50)
    for after in (budget, Budget(store, "neurons", DAY, 100, 0, clock)):
        with pytest.raises(OutOfQuota):
            after.reserve(1)


def test_the_server_stops_when_its_free_time_is_used(store, cloud):
    clock, stopped = Clock(), []
    budget = Budget(store, "vcpu_seconds", "%Y-%m", 480, 0, clock)
    awake = Awake(budget, 4, lambda: stopped.append(1), clock)
    assert not awake.is_open()
    awake.count()  # this minute and the one before the start
    clock.now += 59
    assert awake.is_open() and not stopped
    awake.count()  # there are 120 seconds in all
    assert stopped
    clock.now += 1
    assert not awake.is_open()


def test_a_counter_that_fails_closes_the_server_but_does_not_stop_it(cloud):
    cloud.failures["d1"] = (500, {})
    clock, stopped = Clock(), []
    budget = Budget(D1Store(api(cloud), DATABASE), "vcpu_seconds", "%Y-%m", 999, 0, clock)
    awake = Awake(budget, 4, lambda: stopped.append(1), clock)
    awake.count()
    clock.now += 30
    awake.count()
    assert not awake.is_open() and not stopped
    cloud.failures.clear()
    awake.count()
    # The time without a counter is counted later: 60 before, 30 blind, and 60 to come.
    assert awake.is_open()
    assert cloud.database.execute("SELECT used FROM ledger").fetchone()[0] == 600
    cloud.failures["d1"] = (500, {})
    clock.now += 89
    awake.count()
    assert not stopped
    clock.now += 2  # the last minute ended 31 seconds ago
    awake.count()
    assert stopped


def test_a_server_that_cannot_count_at_the_start_stops_soon(cloud):
    cloud.failures["d1"] = (500, {})
    clock, stopped = Clock(), []
    budget = Budget(D1Store(api(cloud), DATABASE), "vcpu_seconds", "%Y-%m", 999, 0, clock)
    awake = Awake(budget, 4, lambda: stopped.append(1), clock)
    awake.count()
    clock.now += 29
    awake.count()
    assert not stopped
    clock.now += 2
    awake.count()
    assert stopped


def test_the_app_may_stop_only_itself(monkeypatch):
    from app import azure

    asked = []

    class Opener:
        def open(self, request, timeout):
            asked.append((request.get_method(), request.full_url, request.headers))
            return io.BytesIO(b'{"access_token": "my-token"}')

    monkeypatch.setattr(azure, "no_redirect", Opener)
    names = {"AZURE_CLIENT_ID": "me", "IDENTITY_ENDPOINT": "http://localhost/token"}
    for name, value in (names | {"IDENTITY_HEADER": "h", "BMO_APP_ID": "/apps/bmo"}).items():
        monkeypatch.setenv(name, value)
    azure.stop_this_app()
    assert asked[0][1].startswith("http://localhost/token?resource=https%3A%2F%2Fmanagement")
    method, url, sent = asked[1]
    assert method == "POST" and sent["Authorization"] == "Bearer my-token"
    assert sent["Content-type"] == "application/json"  # else Azure says 415
    assert url == "https://management.azure.com/apps/bmo/stop?api-version=2026-07-01"
    monkeypatch.delenv("IDENTITY_ENDPOINT")
    azure.stop_this_app()  # does not break the thread that counts


def test_nothing_is_sent_after_a_tap(cloud):
    ai, tapped = workers(cloud), []
    take = ai.neurons.store.take
    ai.neurons.store.take = lambda *values: tapped.append(1) or take(*values)
    token = is_cancelled.set(lambda: bool(tapped))
    try:
        with pytest.raises(Cancelled):
            ai.hear(SECOND)
        assert not any("whisper" in path for path in cloud.paths())

        def broken(_):
            raise OSError

        with pytest.raises(Cancelled):
            first_working([("cloudflare", broken), ("local", str.upper)])("hi")
    finally:
        is_cancelled.reset(token)


def workers(cloud, most=1_000, block=0, token=TOKEN):
    clock = Clock()
    store = D1Store(api(cloud), DATABASE)
    return WorkersAi(api(cloud, token), Budget(store, "neurons", DAY, most, block, clock))


def test_cloudflare_hears_and_thinks_and_counts_what_was_used(cloud):
    ai = workers(cloud)
    assert ai.hear(SECOND) == HEARD
    assert ai.neurons.left == 0
    messages = [{"role": "user", "content": "Why?"}]
    assert ai.think(messages) == (ANSWER, False)
    worst = 20 * 0.009091 + 120 * 0.027273
    # More than reserved should not happen, but then it is counted too.
    assert ai.neurons.left == 0
    spent = cloud.database.execute("SELECT used FROM ledger").fetchone()[0]
    assert spent == pytest.approx(46.63 / 60 + 300 * 0.009091 + 30 * 0.027273)
    assert 300 * 0.009091 + 30 * 0.027273 > worst
    cloud.finish, cloud.usage = "length", None
    ai.neurons.left = 0
    assert ai.think(messages) == (ANSWER, True)
    assert ai.neurons.left == 0


def test_nothing_is_sent_without_quota(cloud):
    ai = workers(cloud, most=0.5)
    sent = len(cloud.calls)
    for ask in (lambda: ai.hear(SECOND), lambda: ai.think([{"content": "Why?"}])):
        with pytest.raises(OutOfQuota):
            ask()
    assert all(path.startswith("d1/") for path in cloud.paths()[sent:])


@pytest.mark.parametrize("code", [3036, 4006])
def test_cloudflare_says_that_nothing_is_left(cloud, code):
    ai = workers(cloud)
    cloud.failures["whisper"] = (429, {"errors": [{"code": code}]})
    with pytest.raises(OutOfQuota):
        ai.hear(SECOND)
    sent = len(cloud.calls)
    with pytest.raises(OutOfQuota):
        ai.think([{"content": "Why?"}])
    assert len(cloud.calls) == sent
    ai.neurons.clock.now += 86_400
    assert ai.think([{"role": "user", "content": "Why?"}])[0] == ANSWER


def test_busy_wrong_key_and_redirect_are_only_errors(cloud):
    ai = workers(cloud)
    for failure in ((429, {"errors": [{"code": 3040}]}), (500, {}), (302, {})):
        cloud.failures["whisper"] = failure
        with pytest.raises(urllib.error.HTTPError):
            ai.hear(SECOND)
    assert not any("elsewhere" in path for path in cloud.paths())
    assert not ai.neurons.is_empty
    cloud.failures.clear()
    ai.api = api(cloud, "x" * 40)
    with pytest.raises(urllib.error.HTTPError):
        ai.hear(SECOND)


def companion(cloud, store, key, heard):
    said = []

    def say(text):
        said.append(text)
        return np.zeros(10, np.float32)

    cloud.heard = heard
    ai = workers(cloud)
    box = TalkBox(store, key, 1_800) if key else None
    made = Companion(ai.hear, ai.think, say, box)
    made.said = said
    return made


def turn(made):
    answer, *_ = made.answer(bytes(32_000), threading.Event())
    made.remember(answer)
    return answer


def test_the_talk_survives_a_restart_but_nobody_can_read_it(cloud, store, tmp_path):
    key = Fernet.generate_key().decode()
    turn(companion(cloud, store, key, HEARD))
    assert b"sky" not in store.load()
    after = companion(cloud, store, key, "Tell me more about that.")
    turn(after)
    asked = [body for path, body in cloud.calls if path.endswith("completions")][-1]
    assert [m["content"] for m in asked["messages"][1:]] == [
        HEARD,
        ANSWER,
        "Tell me more about that.",
    ]
    # Another key cannot open it, and then it is deleted.
    other = companion(cloud, store, Fernet.generate_key().decode(), HEARD)
    assert other.recall() == [] and store.load() is None
    # Without a key nothing is stored.
    turn(companion(cloud, store, None, HEARD))
    assert store.load() is None


def test_an_old_talk_is_deleted_and_so_is_one_to_forget(cloud, store, monkeypatch):
    key = Fernet.generate_key().decode()
    made = companion(cloud, store, key, HEARD)
    turn(made)
    now = time.time()
    monkeypatch.setattr(time, "time", lambda: now + 1_801)
    assert made.recall() == [] and store.load() is None
    monkeypatch.undo()
    turn(made)
    assert store.load()
    cloud.heard = "BMO, please forget our conversation."
    assert turn(made).action == "none" and made.said[-1] == FORGOTTEN
    assert made.recall() == [] and store.load() is None


def test_an_old_talk_is_deleted_at_the_start_and_in_the_last_second(cloud, store, monkeypatch):
    key = Fernet.generate_key().decode()
    made = companion(cloud, store, key, HEARD)
    turn(made)
    ends = made.box.load()[1]
    monkeypatch.setattr(time, "time", lambda: float(ends))
    after = companion(cloud, store, key, HEARD)
    for _ in range(100):
        if store.load() is None:
            break
        time.sleep(0.02)
    assert store.load() is None and after.talk == []


def test_an_old_talk_is_deleted_when_the_first_look_fails(cloud, monkeypatch):
    store, key = D1Store(api(cloud), DATABASE), Fernet.generate_key().decode()
    made = companion(cloud, store, key, HEARD)
    turn(made)
    ends = made.box.load()[1]
    monkeypatch.setattr(time, "time", lambda: float(ends))
    monkeypatch.setattr("app.ai.LOOK_AGAIN_SECONDS", 0.05)
    cloud.failures["d1"] = (500, {})
    companion(cloud, store, key, HEARD)
    time.sleep(0.2)
    cloud.failures.clear()
    assert store.load() is not None
    for _ in range(100):
        if store.load() is None:
            break
        time.sleep(0.02)
    assert store.load() is None


def test_a_tap_while_forgetting_waits_keeps_the_talk(cloud, store):
    made = companion(cloud, store, Fernet.generate_key().decode(), HEARD)
    turn(made)
    token = is_cancelled.set(lambda: True)
    try:
        with pytest.raises(Cancelled):
            made.forget()
    finally:
        is_cancelled.reset(token)
    assert len(made.recall()) == 2 and store.load()


def test_bmo_says_when_the_free_use_is_over(cloud, store):
    made = companion(cloud, store, None, HEARD)
    made.think = workers(cloud, most=1).think
    answer = turn(made)
    assert made.said == [NOTHING_LEFT]
    assert (answer.action, answer.emotion, made.talk) == ("none", "worried", [])


def test_bmo_does_not_say_so_when_nobody_can_count(cloud, store):
    made = companion(cloud, store, None, HEARD)
    made.think = workers(cloud).think
    cloud.failures["d1"] = (500, {})
    with pytest.raises(AiError):
        turn(made)
    assert made.said == []


def test_the_next_provider_helps_out(capsys):
    def broken(_):
        raise OSError("my secret plan")

    assert first_working([("cloudflare", broken), ("local", str.upper)])("hi") == "HI"
    assert "secret" not in capsys.readouterr().out
    with pytest.raises(OSError):
        first_working([("local", str.upper), ("cloudflare", broken)][::-1][:1])("hi")


def test_settings_that_would_cost_money_or_privacy_are_refused(tmp_path):
    known = {"local", "cloudflare"}
    assert names_in({}, "BMO_EARS", known) == ["local"]
    for value in ("local,cloudflare", "other", "", "local,local"):
        with pytest.raises(RuntimeError):
            names_in({"BMO_EARS": value}, "BMO_EARS", known)
    for value in ("10000", "0", "nan", "-1"):
        with pytest.raises(RuntimeError):
            limit_in({"X": value}, "X", 9_000)
    with pytest.raises(RuntimeError):
        store_in({})
    settings = {"BMO_MODELS": str(tmp_path), "BMO_EARS": "cloudflare"}
    with pytest.raises(RuntimeError, match="CLOUDFLARE_ACCOUNT_ID"):
        companion_from(settings, FileStore(tmp_path))
    with pytest.raises(RuntimeError, match="TOKEN"):
        Api(ACCOUNT, "short")


def test_the_file_is_complete_json(tmp_path):
    store = FileStore(tmp_path)
    store.ledger.write_text("{}")
    store.take("neurons", "2026-12-31", 2.5, 10)
    assert json.loads(store.ledger.read_bytes()) == {"neurons": ["2026-12-31", 2.5]}
    assert [path.name for path in tmp_path.iterdir()] == ["ledger.json"]
