#!/usr/bin/env python3
"""Synthesise PLOUTO's music loops and sound effects into assets/audio.

Run from the project root:  python tools/synth_audio.py

Music is 44.1 kHz stereo 16-bit, sound effects are 44.1 kHz mono 16-bit.
Every track is built on a periodic buffer: notes that run past the loop end
wrap to the start, and all filters, delays and reverbs are applied circularly.
That makes each loop seamless by construction. The output is deterministic
(fixed seeds), so re-running the script reproduces the same files.
"""

import os
import wave

import numpy as np
from scipy import signal
from scipy.fft import irfft, next_fast_len, rfft

SR = 44100
AUDIO_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "audio")

# RMS levels of the effects this file replaces, so the mix keeps its balance.
# New effects get levels chosen to sit with them.
SFX_RMS_DB = {
    "hit": -15.2,
    "hit_crit": -16.5,
    "kill": -13.7,
    "kill_big": -12.3,
    "explode": -10.0,
    "boss_die": -12.0,
    "hurt": -13.2,
    "dash": -15.8,
    "shot_basic": -11.5,
    "shot_heavy": -12.6,
    "shot_railgun": -15.2,
    "shot_flak": -16.8,
    "ultra_fire": -12.5,
    "ui_click": -20.0,
    "ui_hover": -21.7,
    "wave_clear": -15.8,
    "perfect_dodge": -15.5,
    "boss_break": -11.5,
    "signature_cast": -14.0,
    "evolution": -13.5,
    "reroll": -17.0,
    "heartbeat": -12.5,
}


# ---------------------------------------------------------------- primitives

def midi_hz(m):
    return 440.0 * 2.0 ** ((m - 69) / 12.0)


def tline(n):
    return np.arange(n) / SR


def polyblep(ph, dt):
    out = np.zeros_like(ph)
    m = ph < dt
    x = ph[m] / dt
    out[m] = x + x - x * x - 1.0
    m = ph > 1.0 - dt
    x = (ph[m] - 1.0) / dt
    out[m] = x * x + x + x + 1.0
    return out


def saw(f, n):
    ph = (np.arange(n) * f / SR) % 1.0
    return 2.0 * ph - 1.0 - polyblep(ph, f / SR)


def square(f, n):
    ph = (np.arange(n) * f / SR) % 1.0
    naive = np.where(ph < 0.5, 1.0, -1.0)
    return naive + polyblep(ph, f / SR) - polyblep((ph + 0.5) % 1.0, f / SR)


def supersaw(f, n, detune=0.008):
    out = np.zeros(n)
    for d in (-1.0, -0.5, 0.0, 0.5, 1.0):
        out += saw(f * (1.0 + d * detune), n)
    return out / 5.0


def sweep(f0, f1, n, phase0=0.0):
    """Exponential sine sweep from f0 to f1 over n samples."""
    t = tline(n)
    freq = f0 * (f1 / f0) ** (t / max(n / SR, 1e-6))
    return np.sin(phase0 + 2.0 * np.pi * np.cumsum(freq) / SR)


def ar(n, attack, tau):
    t = tline(n)
    return np.minimum(t / max(attack, 1e-4), 1.0) * np.exp(-t / tau)


def pad_env(n, attack, rel):
    t = tline(n)
    r = np.clip((n - 1 - np.arange(n)) / max(rel * SR, 1.0), 0.0, 1.0)
    return np.minimum(t / attack, 1.0) * r


def biquad(kind, fc, q):
    w0 = 2.0 * np.pi * fc / SR
    alpha = np.sin(w0) / (2.0 * q)
    c = np.cos(w0)
    if kind == "lp":
        b = np.array([(1 - c) / 2, 1 - c, (1 - c) / 2])
    else:
        b = np.array([(1 + c) / 2, -(1 + c), (1 + c) / 2])
    a = np.array([1 + alpha, -2 * c, 1 - alpha])
    return b / a[0], a / a[0]


def lp_note(x, fc, q=0.7):
    """Causal resonant low-pass for a single note."""
    b, a = biquad("lp", fc, q)
    return signal.lfilter(b, a, x)


def lpf(x, fc):
    return signal.sosfilt(signal.butter(4, fc, "low", fs=SR, output="sos"), x)


def hpf(x, fc):
    return signal.sosfilt(signal.butter(4, fc, "high", fs=SR, output="sos"), x)


def bpf(x, lo, hi):
    return signal.sosfilt(signal.butter(4, [lo, hi], "band", fs=SR, output="sos"), x)


def circ_filter(x, kind, fc, q=0.7):
    """Biquad applied to a whole periodic buffer, exactly circular."""
    b, a = biquad(kind, fc, q)
    n = len(x)
    w = 2.0 * np.pi * np.arange(n // 2 + 1) / n
    _, h = signal.freqz(b, a, worN=w)
    return irfft(rfft(x) * h, n=n)


def circ_conv(x, h):
    """Linear convolution folded onto the period of x, so tails wrap to the start."""
    n, m = len(x), len(h)
    total = n + m - 1
    nfft = next_fast_len(total)
    y = irfft(rfft(x, nfft) * rfft(h, nfft), nfft)[:total]
    out = y[:n].copy()
    out[: m - 1] += y[n:total]
    return out


def schroeder_ir(seconds, offset):
    """Four parallel combs into two all-passes, as one impulse response."""
    n = int(seconds * SR)
    comb_delays = [1187, 1277, 1361, 1433]
    g_comb = 0.84
    ir = np.zeros(n)
    for d in comb_delays:
        d = d + offset
        idx = np.arange(0, n, d)
        ir[idx] += 0.25 * g_comb ** (idx / d)
    for d, g in ((225 + offset, 0.5), (341 + offset, 0.5)):
        b = np.zeros(d + 1)
        a = np.zeros(d + 1)
        b[0], b[d] = -g, 1.0
        a[0], a[d] = 1.0, -g
        ir = signal.lfilter(b, a, ir)
    return ir


REVERB_IR = (schroeder_ir(2.4, 0), schroeder_ir(2.4, 23))


def soft_clip(x, drive):
    return np.tanh(x * drive) / np.tanh(drive)


def duck_gain(positions, n, depth, tau):
    """Sidechain gain: each kick hit pulls the mix down, then it recovers."""
    env = np.zeros(n)
    tail = min(int(4 * tau * SR), n)
    decay = np.exp(-np.arange(tail) / (tau * SR))
    for p in positions:
        idx = (p + np.arange(tail)) % n
        env[idx] += decay
    return 1.0 - depth * np.minimum(env, 1.0)


def write_wav(path, data, channels):
    pcm = np.clip(np.round(data * 32767.0), -32768, 32767).astype("<i2")
    with wave.open(path, "wb") as w:
        w.setnchannels(channels)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())


# -------------------------------------------------------------- music engine

class Track:
    """A loop of whole beats. Every onset is placed modulo the loop length."""

    def __init__(self, beats, bpm, seed):
        self.bpm = bpm
        self.n = self.beat(beats)
        self.rng = np.random.default_rng(seed)
        self.buses = {}
        self.kicks = []

    def beat(self, b):
        return int(round(b * 60.0 / self.bpm * SR))

    def bus(self, name):
        if name not in self.buses:
            self.buses[name] = np.zeros((self.n, 2))
        return self.buses[name]

    def add(self, name, start, sig, pan=0.0):
        """Mix a mono note into a stereo bus, wrapping past the loop end."""
        L = len(sig)
        idx = (start + np.arange(L)) % self.n
        angle = (pan + 1.0) * np.pi / 4.0
        b = self.bus(name)
        b[idx, 0] += np.cos(angle) * sig
        b[idx, 1] += np.sin(angle) * sig

    def secs(self, beats):
        return beats * 60.0 / self.bpm

    # instruments -------------------------------------------------------

    def pad(self, start_b, dur_b, midi, pan, level, cutoff=1800, attack=0.4,
            rel=1.2, bus="pad"):
        n = int((self.secs(dur_b) + rel) * SR)
        sig = supersaw(midi_hz(midi), n) * pad_env(n, attack, rel)
        self.add(bus, self.beat(start_b), lp_note(sig, cutoff, 0.6) * level, pan)

    def bell(self, start_b, midi, dur_b, pan, level, bus="lead", decay=0.9):
        n = int((self.secs(dur_b) + decay) * SR)
        t = tline(n)
        f = midi_hz(midi)
        index = 2.2 * np.exp(-t / 0.35) + 0.15
        mod = np.sin(2.0 * np.pi * 3.5 * f * t)
        sig = np.sin(2.0 * np.pi * f * t + index * mod)
        sig += 0.18 * np.sin(2.0 * np.pi * 2.0 * f * t) * np.exp(-t / (decay * 0.4))
        sig *= np.exp(-t / decay) * np.minimum(t / 0.003, 1.0)
        self.add(bus, self.beat(start_b), sig * level, pan)

    def pluck(self, start_b, dur_b, midi, pan, level, bus, cutoff, tau,
              shape="saw", drive=0.0, q=1.2):
        n = int((self.secs(dur_b) + 3 * tau) * SR)
        f = midi_hz(midi)
        wave_ = saw(f, n) if shape == "saw" else square(f, n)
        sig = lp_note(wave_, cutoff, q) * ar(n, 0.002, tau)
        if drive > 0:
            sig = np.tanh(sig * drive) / np.tanh(drive)
        self.add(bus, self.beat(start_b), sig * level, pan)

    def kick(self, start_b, level, bus="drum"):
        n = int(0.42 * SR)
        t = tline(n)
        f = 45.0 + 130.0 * np.exp(-t / 0.03)
        body = np.sin(2.0 * np.pi * np.cumsum(f) / SR) * np.exp(-t / 0.16)
        click = lpf(self.rng.standard_normal(n), 3500) * np.exp(-t / 0.004) * 0.35
        p = self.beat(start_b)
        self.add(bus, p, (body + click) * level)
        self.kicks.append(p)

    def snare(self, start_b, level, bus="drum"):
        n = int(0.26 * SR)
        t = tline(n)
        tone = np.sin(2.0 * np.pi * 190.0 * t) * np.exp(-t / 0.05) * 0.5
        noise = bpf(self.rng.standard_normal(n), 1500, 7000) * np.exp(-t / 0.09) * 0.8
        self.add(bus, self.beat(start_b), (tone + noise) * level)

    def hat(self, start_b, level, open_=False, bus="drum"):
        n = int((0.16 if open_ else 0.05) * SR)
        t = tline(n)
        tau = 0.10 if open_ else 0.025
        sig = hpf(self.rng.standard_normal(n), 7500) * np.exp(-t / tau)
        self.add(bus, self.beat(start_b), sig * level, pan=float(self.rng.uniform(-0.5, 0.5)))

    def tom(self, start_b, f0, level, bus="drum"):
        n = int(0.42 * SR)
        t = tline(n)
        f = f0 * (1.0 + 0.6 * np.exp(-t / 0.04))
        sig = np.sin(2.0 * np.pi * np.cumsum(f) / SR) * np.exp(-t / 0.18)
        self.add(bus, self.beat(start_b), sig * level)

    def riser(self, start_b, dur_b, level, bus="fx"):
        n = int(self.secs(dur_b) * SR)
        t = tline(n)
        ramp = (t / max(t[-1], 1e-6)) ** 2
        tone = sweep(180.0, 1800.0, n)
        noise = hpf(self.rng.standard_normal(n), 900)
        sig = (0.45 * tone + 0.55 * noise) * ramp
        self.add(bus, self.beat(start_b), sig * level)

    # mixing ------------------------------------------------------------

    def finish(self, rms_db, sidechain=("pad", "bass", "arp"), depth=0.5, tau=0.16,
               delay_beats=0.75, reverb_wet=0.4, master_drive=1.5):
        n = self.n
        if self.kicks and sidechain:
            g = duck_gain(self.kicks, n, depth, tau)[:, None]
            for name in sidechain:
                if name in self.buses:
                    self.buses[name] = self.buses[name] * g

        lead = self.buses.get("lead", np.zeros((n, 2)))
        # Ping-pong delay on the lead, as periodic taps.
        d = self.beat(delay_beats)
        send = lead * 0.5
        delayed = np.zeros((n, 2))
        for k in range(1, 6):
            g_k = 0.45 ** k
            delayed[:, 0] += g_k * np.roll(send[:, 1 if k % 2 else 0], k * d)
            delayed[:, 1] += g_k * np.roll(send[:, 0 if k % 2 else 1], k * d)

        dry = sum(self.buses.values()) + delayed
        rev_in = dry * 0.6
        wet = np.stack([circ_conv(rev_in[:, 0], REVERB_IR[0]),
                        circ_conv(rev_in[:, 1], REVERB_IR[1])], axis=1)
        mix = dry + wet * reverb_wet
        mix = np.stack([circ_filter(mix[:, 0], "hp", 28), circ_filter(mix[:, 1], "hp", 28)], axis=1)
        mix = soft_clip(mix, master_drive)
        # Equal perceived level across tracks, then a hard ceiling at -3 dBFS.
        mix = mix * (10 ** (rms_db / 20.0) / np.sqrt(np.mean(mix ** 2)))
        ceiling = 10 ** (-3.0 / 20.0)
        return np.tanh(mix / ceiling) * ceiling


def music_menu():
    bpm = 85
    prog = [(57, 60, 64), (53, 57, 60), (48, 55, 60), (55, 59, 62)]
    melody = [(0, 69, 2), (2, 72, 1), (3, 76, 1), (4, 74, 2), (6, 72, 1), (7, 69, 1),
              (8, 67, 2), (10, 64, 2), (12, 69, 1), (13, 72, 1), (14, 71, 1), (15, 69, 1)]
    tr = Track(64, bpm, seed=101)
    for i, chord in enumerate(prog):
        start = 16 * i
        for j, m in enumerate(chord):
            tr.pad(start, 16, m, pan=-0.35 + 0.35 * j, level=0.13, cutoff=1700,
                   attack=0.6, rel=1.6)
        for k in range(32):
            tone = chord[[0, 1, 2, 1][k % 4]] + (12 if (k // 4) % 2 else 0)
            tr.pluck(start + k * 0.5, 0.5, tone, pan=0.4 * (1 if k % 2 else -1),
                     level=0.05, bus="arp", cutoff=1300, tau=0.22, shape="square")
        for beat, m, dur in melody:
            tr.bell(start + beat, m, dur, pan=0.25, level=0.15)
    return tr.finish(-15.0, sidechain=(), reverb_wet=0.45, delay_beats=0.75)


def music_game():
    bpm = 118
    chords = [(57, 60, 64), (53, 57, 60), (48, 55, 60), (55, 59, 62)]
    roots = [45, 41, 48, 43]
    phrase = [(0, 69, 1), (1.5, 72, 0.5), (2, 76, 1), (3.5, 74, 0.5),
              (4, 72, 1), (5, 69, 1), (6, 67, 1), (7, 69, 1)]
    tr = Track(128, bpm, seed=202)

    def full(bar):
        return not (16 <= bar < 20)

    for bar in range(32):
        b0 = 4 * bar
        c = (bar // 2) % 4
        chord = chords[c]
        if bar % 2 == 0:
            for j, m in enumerate(chord):
                tr.pad(b0, 8, m, pan=-0.3 + 0.3 * j, level=0.11, cutoff=2300,
                       attack=0.25, rel=0.7)
        if bar % 4 == 0:
            for beat, m, dur in phrase:
                shift = 12 if bar >= 20 else 0
                tr.bell(b0 + beat, m + shift, dur, pan=-0.2, level=0.13)
            for beat, m, dur in phrase:
                tr.bell(b0 + 8 + beat, m + (12 if bar >= 20 else 0), dur, pan=-0.2, level=0.13)
        if not full(bar):
            continue
        for beat in range(4):
            tr.kick(b0 + beat, 0.9)
        tr.snare(b0 + 1, 0.55)
        tr.snare(b0 + 3, 0.55)
        steps = 16 if bar >= 20 else 8
        for k in range(steps):
            tr.hat(b0 + k * (4.0 / steps), 0.12 if k % 2 else 0.07, open_=(k % 4 == 3))
        bass_pat = [0, 0, 12, 0, 0, 0, 12, 0]
        for k, off in enumerate(bass_pat):
            tr.pluck(b0 + 0.5 * k, 0.5, roots[c] + off, pan=0.0, level=0.22, bus="bass",
                     cutoff=520, tau=0.2, q=1.1)
        for k in range(16):
            tone = chord[[0, 1, 2, 1][k % 4]] + (12 if (k // 4) % 2 else 0)
            tr.pluck(b0 + 0.25 * k, 0.25, tone, pan=0.5 * (1 if k % 2 else -1),
                     level=0.04, bus="arp", cutoff=2200, tau=0.10, shape="square")
    tr.riser(18 * 4, 8, 0.35)
    return tr.finish(-13.0, sidechain=("pad", "bass"), depth=0.55, tau=0.14, reverb_wet=0.35)


def music_boss():
    bpm = 138
    chords = [(52, 55, 59), (48, 52, 55), (50, 54, 57), (47, 51, 54)]
    roots = [40, 36, 38, 35]
    phrase = [(0, 64, 1), (1.5, 67, 0.5), (2, 71, 1), (3.5, 69, 0.5),
              (4, 67, 1), (5, 64, 1), (6, 62, 1), (7, 64, 1)]
    tr = Track(128, bpm, seed=303)

    for bar in range(32):
        b0 = 4 * bar
        chord = chords[(bar // 2) % 4]
        breakdown = bar in (24, 25)
        if bar % 2 == 0:
            for j, m in enumerate(chord):
                tr.pad(b0, 8, m, pan=-0.4 + 0.4 * j, level=0.10 if not breakdown else 0.16,
                       cutoff=1500, attack=0.15, rel=0.6)
        if breakdown and bar == 24:
            for beat, m, dur in phrase:
                tr.bell(b0 + beat, m, dur, pan=0.15, level=0.16, decay=1.4)
            for beat, m, dur in phrase:
                tr.bell(b0 + 8 + beat, m + 12, dur, pan=-0.15, level=0.12, decay=1.4)
        if breakdown:
            for beat in (0, 2):
                tr.kick(b0 + beat, 0.55)
            continue
        for beat in range(4):
            tr.kick(b0 + beat, 1.0)
        tr.snare(b0 + 1, 0.8)
        tr.snare(b0 + 3, 0.8)
        for k in range(16):
            tr.hat(b0 + 0.25 * k, 0.09 if k % 2 else 0.05, open_=(k % 4 == 2))
        bass_pat = [0, 0, 12, 0, 0, 12, 0, 0]
        for k, off in enumerate(bass_pat):
            tr.pluck(b0 + 0.5 * k, 0.5, roots[(bar // 2) % 4] + off, pan=0.0, level=0.3,
                     bus="bass", cutoff=420, tau=0.22, drive=3.0, q=1.4)
        for k in range(8):
            tone = chord[[0, 1, 2, 1][k % 4]] + 12
            tr.pluck(b0 + 0.5 * k, 0.5, tone, pan=0.5 * (1 if k % 2 else -1), level=0.035,
                     bus="arp", cutoff=2400, tau=0.11, shape="saw", drive=1.5)
        if bar % 4 == 2:
            for beat, m, dur in phrase:
                tr.bell(b0 + beat, m + 12, dur, pan=0.2, level=0.11)
    for bar in (23, 31):
        for k, midi in zip((2, 2.5, 3, 3.5), (40, 40, 38, 36)):
            tr.tom(4 * bar + k, midi_hz(midi), 0.6)
    tr.riser(22 * 4, 8, 0.35)
    tr.riser(30 * 4, 8, 0.4)
    return tr.finish(-12.5, sidechain=("pad", "bass", "arp"), depth=0.6, tau=0.13,
                     reverb_wet=0.3, master_drive=2.0)


def music_game_over():
    bpm = 60
    chords = [(57, 60, 64), (53, 57, 60), (50, 53, 57), (52, 56, 59), (57, 60, 64), (52, 56, 59)]
    phrase = [(0, 76, 2), (2, 74, 1), (3, 72, 1), (4, 71, 2), (6, 69, 2)]
    tr = Track(24, bpm, seed=404)
    for bar, chord in enumerate(chords):
        b0 = 4 * bar
        for j, m in enumerate(chord):
            tr.pad(b0, 4, m, pan=-0.3 + 0.3 * j, level=0.14, cutoff=1100,
                   attack=0.9, rel=2.0)
        tr.kick(b0, 0.45)
    for start in (0, 8, 16):
        for beat, m, dur in phrase:
            tr.bell(start + beat, m, dur, pan=0.1, level=0.16, decay=1.6)
    n = int(tr.secs(24) * SR)
    t = tline(n)
    for f_midi, lvl in ((28, 0.16), (33, 0.09)):
        drone = np.sin(2.0 * np.pi * midi_hz(f_midi) * t) * (0.7 + 0.3 * np.sin(2 * np.pi * 0.1 * t))
        tr.add("pad", 0, drone * lvl)
    return tr.finish(-15.0, sidechain=("pad",), depth=0.35, tau=0.2, reverb_wet=0.6,
                     delay_beats=1.5)


# ------------------------------------------------------------ sound effects

def fm_bell(f, dur, index=1.5, decay=0.12):
    n = int(dur * SR)
    t = tline(n)
    mod = np.sin(2.0 * np.pi * 3.5 * f * t)
    sig = np.sin(2.0 * np.pi * f * t + (index * np.exp(-t / decay) + 0.1) * mod)
    return sig * np.exp(-t / decay) * np.minimum(t / 0.002, 1.0)


def place(total_n, parts):
    out = np.zeros(total_n)
    for start_s, sig in parts:
        s = int(start_s * SR)
        e = min(total_n, s + len(sig))
        if s < total_n:
            out[s:e] += sig[: e - s]
    return out


def noise(seed, n):
    return np.random.default_rng(seed).standard_normal(n)


def sfx_hit():
    n = int(0.10 * SR)
    t = tline(n)
    body = np.sin(2 * np.pi * np.cumsum(sweep_freq(190, 110, n)) / SR) * np.exp(-t / 0.035)
    click = hpf(noise(1, n), 2000) * np.exp(-t / 0.004) * 0.8
    return lpf(0.9 * body + 0.35 * click, 5000)


def sweep_freq(f0, f1, n):
    t = tline(n)
    return f0 * (f1 / f0) ** (t / max(n / SR, 1e-6))


def sfx_hit_crit():
    hit = sfx_hit()
    n = len(hit)
    bell = fm_bell(1046.0, 0.10, index=1.0, decay=0.035)
    chirp = sweep(1400, 700, n) * np.exp(-tline(n) / 0.02) * 0.3
    return lpf(place(n, [(0, hit), (0, 0.45 * bell[: n]), (0, chirp)]), 3200)


def sfx_kill():
    n = int(0.35 * SR)
    t = tline(n)
    body = np.sin(2 * np.pi * np.cumsum(sweep_freq(320, 85, n)) / SR) * np.exp(-t / 0.12)
    crackle = bpf(noise(2, n), 300, 3000) * np.exp(-t / 0.06) * 0.35
    return 0.9 * body + crackle


def sfx_kill_big():
    n = int(0.70 * SR)
    t = tline(n)
    sub = np.sin(2 * np.pi * np.cumsum(sweep_freq(140, 40, n)) / SR) * np.exp(-t / 0.25)
    rumble = lpf(noise(3, n), 1200) * np.exp(-t / 0.2) * 0.6
    clap = hpf(noise(4, n), 1500) * np.exp(-t / 0.012) * 0.4
    return sub + rumble + clap


def sfx_explode():
    n = int(0.60 * SR)
    t = tline(n)
    rumble = lpf(noise(5, n), 900) * np.exp(-t / 0.22)
    sub = np.sin(2 * np.pi * np.cumsum(sweep_freq(70, 35, n)) / SR) * np.exp(-t / 0.3) * 0.8
    crackle = hpf(noise(6, n), 1500) * np.exp(-t / 0.05) * 0.35
    return rumble + sub + crackle


def sfx_boss_die():
    n = int(1.8 * SR)
    t = tline(n)
    rumble = lpf(noise(7, n), 700) * np.exp(-t / 0.5) * 0.9
    sub = np.sin(2 * np.pi * np.cumsum(sweep_freq(90, 30, n)) / SR) * np.exp(-t / 0.5) * 0.8
    crack = hpf(noise(8, n), 1200) * np.exp(-t / 0.08) * 0.35
    sparkle = place(n, [(0.25 + 0.12 * i, fm_bell(midi_hz(76 + 2 * i), 0.5, 1.0, 0.18) * 0.3)
                        for i in range(4)])
    return rumble + sub + crack + sparkle


def sfx_hurt():
    n = int(0.25 * SR)
    t = tline(n)
    f = sweep_freq(300, 160, n)
    phase = 2 * np.pi * np.cumsum(f) / SR
    tone = np.sign(np.sin(phase)) * 0.5 + np.sin(phase) * 0.5
    sig = np.tanh(tone * 3.0) / np.tanh(3.0) * np.exp(-t / 0.09) * np.minimum(t / 0.004, 1.0)
    return lpf(sig, 2600)


def sfx_dash():
    n = int(0.22 * SR)
    t = tline(n)
    whoosh = bpf(noise(9, n), 400, 1600) * np.sin(np.pi * np.minimum(t / 0.22, 1.0)) ** 2
    thump = np.sin(2 * np.pi * np.cumsum(sweep_freq(130, 70, n)) / SR) * np.exp(-t / 0.08) * 0.6
    return lpf(whoosh * 1.2 + thump, 2400)


def sfx_shot_basic():
    n = int(0.12 * SR)
    t = tline(n)
    laser = np.sin(2 * np.pi * np.cumsum(sweep_freq(1400, 420, n)) / SR) * np.exp(-t / 0.05)
    click = hpf(noise(10, n), 2500) * np.exp(-t / 0.005) * 0.3
    return lpf(0.8 * laser + click, 3000)


def sfx_shot_heavy():
    n = int(0.24 * SR)
    t = tline(n)
    thump = np.sin(2 * np.pi * np.cumsum(sweep_freq(170, 55, n)) / SR) * np.exp(-t / 0.07)
    body = lpf(noise(11, n), 1200) * np.exp(-t / 0.06) * 0.5
    return thump + body


def sfx_shot_railgun():
    n = int(0.24 * SR)
    t = tline(n)
    crack = hpf(noise(12, n), 3000) * np.exp(-t / 0.01) * 0.6
    sweep_ = np.sin(2 * np.pi * np.cumsum(sweep_freq(2200, 180, n)) / SR) * np.exp(-t / 0.08)
    return lpf(crack + 0.5 * sweep_, 3800)


def sfx_shot_flak():
    n = int(0.20 * SR)
    t = tline(n)
    pop = np.sin(2 * np.pi * np.cumsum(sweep_freq(380, 240, n)) / SR) * np.exp(-t / 0.03)
    burst = bpf(noise(13, n), 600, 1800) * np.exp(-t / 0.05) * 0.6
    return lpf(pop + burst, 3000)


def sfx_ultra_fire():
    n = int(0.70 * SR)
    t = tline(n)
    charge_n = int(0.30 * SR)
    charge = sweep(200, 1200, charge_n) * np.linspace(0.1, 0.8, charge_n)
    release = noise(14, n - charge_n)
    tr = np.exp(-tline(len(release)) / 0.12)
    boom = np.sin(2 * np.pi * np.cumsum(sweep_freq(60, 30, n - charge_n)) / SR) * np.exp(-tline(n - charge_n) / 0.22)
    tail = lpf(release, 1600) * tr * 0.7
    return place(n, [(0, charge), (0.30, boom + tail)])


def sfx_ui_click():
    n = int(0.04 * SR)
    t = tline(n)
    tone = np.sin(2 * np.pi * 1800 * t) * np.exp(-t / 0.006)
    click = hpf(noise(15, n), 3000) * np.exp(-t / 0.002) * 0.3
    return lpf(tone + click, 3200)


def sfx_ui_hover():
    n = int(0.05 * SR)
    t = tline(n)
    tone = np.sin(2 * np.pi * 1300 * t) * np.exp(-t / 0.02)
    tone2 = np.sin(2 * np.pi * 1950 * t) * np.exp(-t / 0.012) * 0.25
    return tone + tone2


def sfx_wave_clear():
    n = int(0.70 * SR)
    notes = [(0.0, 72), (0.09, 76), (0.18, 79)]
    parts = [(s, fm_bell(midi_hz(m), 0.5, 1.2, 0.16)) for s, m in notes]
    shimmer = bpf(noise(16, n), 6000, 9000) * np.exp(-tline(n) / 0.3) * 0.08
    return lpf(place(n, parts + [(0, shimmer)]), 3600)


def sfx_perfect_dodge():
    n = int(0.70 * SR)
    t = tline(n)
    env = np.sin(np.pi * np.minimum(t / 0.5, 1.0)) ** 2 * np.exp(-t / 0.35)
    whoosh = bpf(noise(17, n), 800, 2800) * env
    warp = sweep(2500, 600, int(0.35 * SR)) * np.exp(-tline(int(0.35 * SR)) / 0.15) * 0.5
    bell = fm_bell(1568.0, 0.5, index=2.0, decay=0.22) * 0.55
    return place(n, [(0, whoosh * 0.8), (0, warp), (0.12, bell)])


def sfx_boss_break():
    n = int(1.6 * SR)
    t = tline(n)
    rng = np.random.default_rng(18)
    glints = []
    for _ in range(40):
        start = rng.uniform(0.0, 0.45)
        length = int(rng.uniform(0.01, 0.05) * SR)
        g = hpf(rng.standard_normal(length), 3500) * np.exp(-tline(length) / rng.uniform(0.008, 0.03))
        glints.append((start, g * rng.uniform(0.3, 0.7)))
    shatter = place(n, glints)
    impact = np.sin(2 * np.pi * np.cumsum(sweep_freq(90, 28, n)) / SR) * np.exp(-t / 0.35)
    rumble = lpf(noise(19, n), 400) * np.exp(-t / 0.25) * 0.8
    return shatter + impact + rumble


def sfx_signature_cast():
    n = int(0.90 * SR)
    t = tline(n)
    ramp = (t / t[-1]) ** 1.6
    charge = np.sin(2 * np.pi * np.cumsum(sweep_freq(60, 320, n)) / SR) * ramp
    dissonance = (np.sin(2 * np.pi * 110 * t) + np.sin(2 * np.pi * 116.5 * t)) * 0.4 * ramp
    rising_noise = lpf(noise(20, n), 900 + 1600 * t[-1]) * ramp * 0.35
    return lpf(0.6 * charge + dissonance + rising_noise, 2600)


def sfx_evolution():
    n = int(1.8 * SR)
    t = tline(n)
    notes = [(0.0, 67), (0.12, 71), (0.24, 74), (0.36, 79), (0.6, 83)]
    parts = [(s, fm_bell(midi_hz(m), 0.7, 1.2, 0.3) * 0.55) for s, m in notes]
    shimmer = bpf(noise(21, n), 6000, 10000) * (0.5 + 0.5 * np.sin(2 * np.pi * 6 * t)) * np.exp(-t / 0.9) * 0.12
    rise = sweep(400, 1600, int(0.5 * SR)) * np.exp(-tline(int(0.5 * SR)) / 0.25) * 0.2
    return lpf(place(n, parts + [(0, shimmer), (0, rise)]), 3800)


def sfx_reroll():
    n = int(0.25 * SR)
    rng = np.random.default_rng(22)
    clicks = []
    for _ in range(14):
        start = rng.uniform(0.0, 0.22)
        length = int(0.02 * SR)
        c = bpf(rng.standard_normal(length), 700, 2200) * np.exp(-tline(length) / 0.006)
        clicks.append((start, c * rng.uniform(0.4, 0.9)))
    body = lpf(noise(23, n), 800) * np.exp(-tline(n) / 0.1) * 0.2
    return place(n, clicks + [(0, body)])


def sfx_heartbeat():
    n = int(0.45 * SR)
    t = tline(n)
    thump_len = int(0.2 * SR)
    tt = tline(thump_len)
    thump = np.sin(2 * np.pi * np.cumsum(sweep_freq(62, 40, thump_len)) / SR) * np.exp(-tt / 0.06)
    tail = lpf(noise(24, thump_len), 150) * np.exp(-tt / 0.02) * 0.3
    return place(n, [(0, thump + tail), (0.18, 0.7 * (thump + tail))])


SFX = {
    "hit": sfx_hit,
    "hit_crit": sfx_hit_crit,
    "kill": sfx_kill,
    "kill_big": sfx_kill_big,
    "explode": sfx_explode,
    "boss_die": sfx_boss_die,
    "hurt": sfx_hurt,
    "dash": sfx_dash,
    "shot_basic": sfx_shot_basic,
    "shot_heavy": sfx_shot_heavy,
    "shot_railgun": sfx_shot_railgun,
    "shot_flak": sfx_shot_flak,
    "ultra_fire": sfx_ultra_fire,
    "ui_click": sfx_ui_click,
    "ui_hover": sfx_ui_hover,
    "wave_clear": sfx_wave_clear,
    "perfect_dodge": sfx_perfect_dodge,
    "boss_break": sfx_boss_break,
    "signature_cast": sfx_signature_cast,
    "evolution": sfx_evolution,
    "reroll": sfx_reroll,
    "heartbeat": sfx_heartbeat,
}


def level_sfx(x, target_db):
    """Match RMS to the target, then soft-limit so the peak stays under -1 dBFS."""
    x = x - np.mean(x)
    ceiling = 0.89
    for _ in range(4):
        rms = np.sqrt(np.mean(x ** 2)) + 1e-12
        x = x * (10 ** (target_db / 20.0) / rms)
        peak = np.max(np.abs(x))
        if peak > ceiling:
            x = np.tanh(x / ceiling) * ceiling
    fade = min(int(0.002 * SR), len(x) // 2)
    x[:fade] *= np.linspace(0.0, 1.0, fade)
    x[-fade:] *= np.linspace(1.0, 0.0, fade)
    return x


MUSIC = {
    "menu": music_menu,
    "game": music_game,
    "boss": music_boss,
    "game_over": music_game_over,
}


def main():
    os.makedirs(AUDIO_DIR, exist_ok=True)
    for name, build in MUSIC.items():
        data = build()
        write_wav(os.path.join(AUDIO_DIR, f"music_{name}.wav"), data, 2)
        print(f"music_{name}.wav  {len(data) / SR:.2f} s")
    for name, build in SFX.items():
        data = level_sfx(build(), SFX_RMS_DB[name])
        write_wav(os.path.join(AUDIO_DIR, f"sfx_{name}.wav"), data, 1)
        print(f"sfx_{name}.wav  {len(data) / SR:.3f} s")


if __name__ == "__main__":
    main()
