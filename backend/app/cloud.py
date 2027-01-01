"""The server for a container: no mock answers, and no start without a key.

Start with `uvicorn app.cloud:app`. The platform in front of it does the encryption.
"""

import os

from .azure import stop_this_app
from .main import create_app
from .providers import awake_in, companion_from, store_in

store = store_in(os.environ)
# Before the models, because loading them costs time too.
awake = awake_in(os.environ, store, stop_this_app)
awake.start()
companion = companion_from(os.environ, store)
# The first sentence takes longer, so nobody should wait for it.
companion.say("Hi.")
app = create_app(environment="production", ai=companion, is_open=awake.is_open)
