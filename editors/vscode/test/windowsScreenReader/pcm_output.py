"""File output for the portable NVDA test on a runner without a sound device."""

from ctypes import string_at
from functools import partial
from types import SimpleNamespace

import synthDriverHandler
from synthDrivers import _espeak


class PcmOutput:
    def __init__(self, path, accepts, *, channels, samplesPerSec, bitsPerSample, outputDevice):
        if (channels, bitsPerSample) != (1, 16) or samplesPerSec <= 0:
            raise ValueError("Expected mono 16-bit eSpeak PCM output")
        self.samplesPerSec = samplesPerSec
        self.nonzero_bytes = 0
        self._accepts = accepts
        self._stream = path.open("wb", buffering=0)

    def feed(self, data, size=None, onDone=None):
        if self._accepts():
            samples = data[:size] if isinstance(data, bytes) else string_at(data, size)
            if self._stream.write(samples) != len(samples):
                raise OSError("Incomplete write to the NVDA PCM capture")
            self.nonzero_bytes += len(samples) - samples.count(0)
        if onDone:
            onDone()

    def idle(self):
        self._stream.flush()

    def stop(self):
        self._stream.flush()

    def pause(self, switch):
        if switch:
            self._stream.flush()

    def close(self):
        self._stream.close()


def start_pcm_synth(path, accepts):
    # NVDA 2026.3.1 constructs the eSpeak driver output during initialization.
    wave_module = _espeak.nvwave
    _espeak.nvwave = SimpleNamespace(WavePlayer=partial(PcmOutput, path, accepts))
    try:
        if not synthDriverHandler.setSynth("espeak") or not isinstance(_espeak.player, PcmOutput):
            raise RuntimeError("NVDA could not initialize eSpeak with test PCM output")
        return _espeak.player
    finally:
        _espeak.nvwave = wave_module
