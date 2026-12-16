# Hi-hat, crash, ride — ROM voices

Source: p.5 (HI-HAT, CRASH & RIDE text and block diagram), p.2 parts list.

## Read
- ROMs: HN61256P-PC42 (crash), PC43 (hi-hat), PC44 (ride), 32 KiB each. Data D0–D5 (pins 11, 12, 13, 15, 16, 17) → latch IC68 → resistor array RA9 (6-bit DAC).
- Clock: IC72c/d at "about 60 kHz", divided by two (IC73) → ~30 kHz.
- Hi-hat address table: open plays 0x0000 up to 0x6000, closed 0x6000–0x7FFF (counter stops at 110 0000 0000 0000 open, 010 0000 0000 0000 closed).
- Hi-hat decay: C135 through R452 100k + VR23 1M (open) or R451 10k + VR21 100k (closed), into the anti-log VCA (IC67a, Q84, Q85).

## Guessed
- C135 = 1 µF (not legible): gives 10–110 ms closed, 0.1–1.1 s open time constants.
- Anti-log VCA: modelled as gain = exponential envelope.
- Crash/ride envelope: the text says it is rebuilt from ROM addresses through an anti-log converter; the curve is not given. Modelled as e^(−3·address/32768).
- Crash/ride TUNE: ROM clock ×0.75–1.25 (range not given).
- Post-DAC filtering (IC67b, Q80 network): not modelled; zero-order hold at the ROM clock.
- Accent: gain = accent volts / 10 V (accent network not traced).

## ROM dumps
Not included and never downloaded. Put your own 32 KiB dumps at `~/.tr909/roms/{hihat,crash,ride}.bin` (or set `TR909_ROMS`).

Without them each voice plays a **stand-in that is not the 909 sound**: six detuned square waves (205–800 Hz) mixed with the NOISE net, through two one-pole high-passes (hi-hat 7 kHz, crash 4 kHz, ride 6.5 kHz). It goes through the same envelopes, knobs and ROM-length timing, so patterns and decay knobs behave as with real dumps.
