"""Record synthesized speech from the isolated VS Code test process."""

import json
import os
from pathlib import Path

import buildVersion
import core
import globalPluginHandler
import speech
import synthDriverHandler as synth
import winUser
from speech.commands import IndexCommand
from speech.extensions import pre_speechCanceled


class GlobalPlugin(globalPluginHandler.GlobalPlugin):
    def __init__(self):
        super().__init__()
        self.process = int(os.environ["FERROUI_NVDA_CODE_PID"])
        self.receipts = Path(os.environ["FERROUI_NVDA_SPEECH"])
        self.output = None
        self.pending = {}
        synth.pre_synthSpeak.register(self._submitted)
        synth.synthIndexReached.register(self._finished)
        pre_speechCanceled.register(self._cancelled)
        core.postNvdaStartup.register(self._ready)

    def _ready(self):
        if path := os.environ.get("FERROUI_NVDA_PCM"):
            from .pcm_output import start_pcm_synth

            speech.cancelSpeech()
            self.output = start_pcm_synth(Path(path), self._has_foreground)
        self.receipts.with_suffix(".ready").write_text(
            f"{buildVersion.version} ({synth.getSynth().name})", encoding="utf-8",
        )

    def _has_foreground(self):
        window = winUser.getForegroundWindow()
        return bool(window and winUser.getWindowThreadProcessID(window)[0] == self.process)

    def _submitted(self, speechSequence):
        if not self._has_foreground():
            return
        end = next((item.index for item in reversed(speechSequence) if isinstance(item, IndexCommand)), None)
        text = " ".join(item.strip() for item in speechSequence if isinstance(item, str)).strip()
        if end is not None and text:
            offset = self.output.nonzero_bytes if self.output else 0
            self.pending[end] = (text, offset)
            self._record("submitted", text)

    def _finished(self, index):
        if utterance := self.pending.pop(index, None):
            text, offset = utterance
            audio_bytes = self.output.nonzero_bytes - offset if self.output else None
            self._record("completed", text, audio_bytes)

    def _record(self, state, text, audio_bytes=None):
        record = {"state": state, "text": text}
        if audio_bytes is not None:
            record["audioBytes"] = audio_bytes
        with self.receipts.open("a", encoding="utf-8") as stream:
            stream.write(json.dumps(record, ensure_ascii=False) + "\n")

    def _cancelled(self):
        self.pending.clear()

    def terminate(self):
        core.postNvdaStartup.unregister(self._ready)
        pre_speechCanceled.unregister(self._cancelled)
        synth.synthIndexReached.unregister(self._finished)
        synth.pre_synthSpeak.unregister(self._submitted)
