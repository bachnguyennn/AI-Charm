"""Deterministic portfolio intent recognition and action selection."""

import re
from urllib.parse import parse_qs, urlsplit


ACTION_ALLOWLIST = frozenset(
    {
        "none",
        "show_qr",
        "return_idle",
        "tell_time",
        "dance",
        "sleep",
        "wake",
    }
)

_PORTFOLIO_INTENTS = {
    "portfolio": ("portfolio", "portfolio overview", "home", "show qr", "qr code"),
    "projects": ("projects", "project", "work", "my work"),
    "about": ("about", "about me", "who are you"),
    "contact": ("contact", "contact me", "email", "get in touch"),
    "resume": ("resume", "résumé", "cv"),
    "github": ("github", "git hub"),
    "linkedin": ("linkedin", "linked in"),
}
_ACTION_PHRASES = {
    "return_idle": ("return to idle", "go idle", "stop", "cancel"),
    "tell_time": ("tell me the time", "what time is it", "current time", "time"),
    "dance": ("dance", "do a dance"),
    "sleep": ("sleep", "go to sleep"),
    "wake": ("wake", "wake up"),
}
_TOKEN_RE = re.compile(r"[a-z0-9]+")


def _intent_from_qr_payload(text: str) -> tuple[bool, str | None]:
    """Return whether text is a supported QR form and its allowlisted intent."""
    candidate = text.strip()
    if not candidate:
        return False, None

    try:
        parsed = urlsplit(candidate)
    except ValueError:
        return False, None

    if parsed.scheme.lower() == "tick" and parsed.netloc.lower() == "portfolio":
        path_intent = parsed.path.strip("/").lower()
        if path_intent in _PORTFOLIO_INTENTS:
            return True, path_intent
        return True, None

    query_intent = parse_qs(parsed.query).get("intent", [])
    if query_intent:
        normalized = query_intent[0].strip().lower()
        if normalized in _PORTFOLIO_INTENTS:
            return True, normalized
        return True, None
    return False, None


def _contains_phrase(text: str, phrases: tuple[str, ...]) -> bool:
    tokens = " ".join(_TOKEN_RE.findall(text.casefold()))
    return any(
        re.search(
            rf"(?<!\w){re.escape(' '.join(_TOKEN_RE.findall(phrase.casefold())))}(?!\w)",
            tokens,
        )
        for phrase in phrases
    )


def recognize_portfolio_intent(text: str) -> str | None:
    """Match supported QR payloads or fixed portfolio phrase aliases."""
    is_qr_payload, qr_intent = _intent_from_qr_payload(text)
    if is_qr_payload:
        return qr_intent

    for intent, aliases in _PORTFOLIO_INTENTS.items():
        if _contains_phrase(text, aliases):
            return intent
    return None


def action_for_message(text: str) -> str:
    """Select a predefined device action; never derive commands from user input."""
    if recognize_portfolio_intent(text) is not None:
        return "show_qr"
    for action, phrases in _ACTION_PHRASES.items():
        if _contains_phrase(text, phrases):
            return action
    return "none"
