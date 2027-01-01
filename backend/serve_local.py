"""Serve the backend over HTTPS in the local network, for development."""

import argparse
import os
import socket
import ssl
from pathlib import Path

import uvicorn

DEFAULT_DIR = Path(__file__).parent / ".local"


def talk_key(path: Path) -> str:
    """The key for the stored talk. Deleting it makes the stored talk unreadable."""
    from cryptography.fernet import Fernet

    if not path.exists():
        path.touch(mode=0o600)
        path.write_bytes(Fernet.generate_key())
    return path.read_text().strip()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dir", type=Path, default=DEFAULT_DIR)
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=8443)
    parser.add_argument("--ai", type=Path, help="folder with the speech models")
    parser.add_argument("--voice", default="robot", help="name from VOICES in app/ai.py")
    args = parser.parse_args()

    device_env = args.dir / "device.env"
    if not device_env.exists():
        parser.error(f"{device_env} is missing. Run dev_setup.py first.")
    settings = dict(line.split("=", 1) for line in device_env.read_text().splitlines())
    os.environ["DEVICE_SECRET"] = settings["BMO_DEVICE_SECRET"]

    from app.main import create_app

    companion = None
    if args.ai:
        from app.ai import ask_ollama
        from app.providers import companion_from, store_in

        settings = {
            # The environment can choose other providers, see app/providers.py.
            **os.environ,
            "BMO_MODELS": str(args.ai),
            "BMO_VOICE": args.voice,
            "BMO_STATE": str(args.dir),
            "BMO_TALK_KEY": talk_key(args.dir / "talk.key"),
        }
        companion = companion_from(settings, store_in(settings))
        if "local" in settings.get("BMO_MIND", "local"):
            # Loads the language model, so the first question does not wait for it.
            ask_ollama([{"role": "user", "content": "Say hi."}])
        companion.say("Hi.")
    print("Answers:", "real AI" if companion else "mock", flush=True)

    config = uvicorn.Config(
        create_app(ai=companion),
        host=args.host,
        port=args.port,
        ssl_certfile=args.dir / "server.pem",
        ssl_keyfile=args.dir / "server.key",
        access_log=False,
    )
    config.load()
    config.ssl.minimum_version = ssl.TLSVersion.TLSv1_2

    addresses = socket.gethostbyname_ex(socket.gethostname())[2]
    print("Addresses of this computer:", ", ".join(addresses), flush=True)
    uvicorn.Server(config).run()


if __name__ == "__main__":
    main()
