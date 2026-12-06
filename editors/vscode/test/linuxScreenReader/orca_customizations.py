"""Record completed Speech Dispatcher messages from the isolated Orca profile."""

import html
import json
import os
import re
from pathlib import Path
from threading import Lock

from speechd.client import CallbackType, SSIPClient


receipts = Path(os.environ["FERROUI_ORCA_RECEIPTS"])
pcm = Path(os.environ["FERROUI_ORCA_PCM"])
lock = Lock()
audio_cursor = pcm.stat().st_size
speak = SSIPClient.speak


def record(state, text, audio_bytes=0):
    with receipts.open("a", encoding="utf-8") as stream:
        stream.write(json.dumps({"state": state, "text": text, "audioBytes": audio_bytes}) + "\n")


def observed_speak(client, text, callback=None, event_types=None):
    if callback is not None:
        return speak(client, text, callback, event_types)

    source = text.decode("utf-8") if isinstance(text, bytes) else text
    phrase = html.unescape(re.sub(r"<[^>]*>", "", source)).strip()
    offset = pcm.stat().st_size
    with lock:
        record("submitted", phrase)

    def finished(event_type):
        global audio_cursor
        with lock, pcm.open("rb") as stream:
            stream.seek(max(offset, audio_cursor))
            samples = stream.read()
            audio_cursor = stream.tell()
            completed = event_type == CallbackType.END
            audio_bytes = len(samples) - samples.count(0) if completed else 0
            record("completed" if completed else "cancelled", phrase, audio_bytes)

    return speak(client, text, finished, (CallbackType.END, CallbackType.CANCEL))


SSIPClient.speak = observed_speak
