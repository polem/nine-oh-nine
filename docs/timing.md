# Timing and groove

The 909's feel is often put down to loose analog components. The evidence so far points mostly to its firmware, which
this emulation follows. [Firmware reading](./firmware-reading) has the addresses behind each figure.

## What moves a hit

- **Shuffle** delays every second 16th by 0 to 6 ticks, at 48 ticks per quarter note. At 120 BPM the largest setting
  is about 62 ms.
- **The trigger scan** sends hits only at fixed moments, about 1.92 ms apart. Bass drum, snare, low and mid tom share
  one scan. High tom, rim shot, clap, hats and cymbals share the next. A hit therefore lands up to 3.84 ms late, by an
  amount that changes from step to step.
- **Flam** repeats a drum after about 19 to 46 ms, whatever the tempo.

Accents change the level of a hit, not its timing.

## Compared with a real unit

We measured hit times in two YouTube videos of a real 909:
[Doctor Mix](https://www.youtube.com/watch?v=LKiWt8IcMmM) and [BB Squelch](https://www.youtube.com/watch?v=nCItDb88JdA).
The emulator was rendered at 120 BPM and put through similar audio compression.

| | Real 909 | Emulator |
|---|---|---|
| Deviation from an even step (RMS) | 1.16–1.38 ms | 1.22 ms |
| Spread of that deviation (5th to 95th percentile) | 3.5–4.4 ms | 3.5 ms |
| Shuffled 16ths, in ticks | 12.98 / 11.02, and about 15 / 9 | 13 / 11 and 15 / 9 |

The deviation figures come from four Doctor Mix passages. Shuffle comes from four passages across both videos.

Real hits also drift and then jump by about 3.8 ms, as a scan would make them do.

## What is still open

The emulator's scan is perfectly steady, and the real one doesn't appear to be. Gaps between hits wander by up to about
a millisecond, and the two recordings give different estimates of the scan period. The clock, the firmware's workload,
video editing or our hit detection could each explain it.

An uncompressed recording of a real unit's separate outputs, playing only closed hi-hats at a few tempos, would settle
it. If you can make one, please [open an issue](https://github.com/polem/nine-oh-nine/issues).

Component differences between units do change the sound: see the [fidelity audit](./fidelity-audit#against-recordings-of-real-units).
