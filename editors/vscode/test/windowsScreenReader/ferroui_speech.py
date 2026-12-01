"""Record synthesized speech from the isolated VS Code test process."""

import json
import os
from pathlib import Path

import buildVersion
import core
import globalPluginHandler
import synthDriverHandler as synth
import winUser
from speech.commands import IndexCommand
from speech.extensions import pre_speechCanceled


class GlobalPlugin(globalPluginHandler.GlobalPlugin):
    def __init__(self):
        super().__init__()
        self.process = int(os.environ["FERROUI_NVDA_CODE_PID"])
        self.receipts = Path(os.environ["FERROUI_NVDA_SPEECH"])
        self.pending = {}
        synth.pre_synthSpeak.register(self._submitted)
        synth.synthIndexReached.register(self._finished)
        pre_speechCanceled.register(self._cancelled)
        core.postNvdaStartup.register(self._ready)

    def _ready(self):
        self.receipts.with_suffix(".ready").write_text(
            f"{buildVersion.version} ({synth.getSynth().name})", encoding="utf-8",
        )

    def _submitted(self, speechSequence):
        window = winUser.getForegroundWindow()
        if not window or winUser.getWindowThreadProcessID(window)[0] != self.process:
            return
        end = next((item.index for item in reversed(speechSequence) if isinstance(item, IndexCommand)), None)
        text = " ".join(item.strip() for item in speechSequence if isinstance(item, str)).strip()
        if end is not None and text:
            self.pending[end] = text
            self._record("submitted", text)

    def _finished(self, index):
        if text := self.pending.pop(index, None):
            self._record("completed", text)

    def _record(self, state, text):
        with self.receipts.open("a", encoding="utf-8") as stream:
            stream.write(json.dumps({"state": state, "text": text}, ensure_ascii=False) + "\n")

    def _cancelled(self):
        self.pending.clear()

    def terminate(self):
        core.postNvdaStartup.unregister(self._ready)
        pre_speechCanceled.unregister(self._cancelled)
        synth.synthIndexReached.unregister(self._finished)
        synth.pre_synthSpeak.unregister(self._submitted)
