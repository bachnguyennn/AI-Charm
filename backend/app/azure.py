"""Lets the server switch off its own app in Azure, and nothing else."""

import json
import os
import urllib.parse
import urllib.request

from .cloudflare import no_redirect

AZURE = "https://management.azure.com"


def stop_this_app() -> None:
    """Stop until the owner starts the app again. To refuse requests still costs time."""
    print("No free time left, so this app stops itself", flush=True)
    query = urllib.parse.urlencode(
        {
            "resource": f"{AZURE}/",
            "api-version": "2019-08-01",
            "client_id": os.environ["AZURE_CLIENT_ID"],
        }
    )
    opener = no_redirect()
    try:
        ask = urllib.request.Request(
            f"{os.environ['IDENTITY_ENDPOINT']}?{query}",
            headers={"X-IDENTITY-HEADER": os.environ["IDENTITY_HEADER"]},
        )
        with opener.open(ask, timeout=10) as answer:
            token = json.load(answer)["access_token"]
        stop = urllib.request.Request(
            f"{AZURE}{os.environ['BMO_APP_ID']}/stop?api-version=2026-07-01",
            data=b"",
            # Without a type Python sends the one of a form, and Azure refuses that.
            headers={
                "Authorization": f"Bearer {token}",
                "Content-Type": "application/json",
            },
        )
        opener.open(stop, timeout=10).close()
    except Exception as error:
        # Tried again in a few seconds.
        name = f"{type(error).__name__} {getattr(error, 'code', '')}"
        print(f"The app could not be stopped: {name}", flush=True)
