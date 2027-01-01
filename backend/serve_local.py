"""Serve the backend over HTTPS in the local network, for development."""

import argparse
import os
import socket
import ssl
from pathlib import Path

import uvicorn

DEFAULT_DIR = Path(__file__).parent / ".local"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dir", type=Path, default=DEFAULT_DIR)
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=8443)
    args = parser.parse_args()

    device_env = args.dir / "device.env"
    if not device_env.exists():
        parser.error(f"{device_env} is missing. Run dev_setup.py first.")
    settings = dict(line.split("=", 1) for line in device_env.read_text().splitlines())
    os.environ["DEVICE_SECRET"] = settings["BMO_DEVICE_SECRET"]

    config = uvicorn.Config(
        "app.main:app",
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
