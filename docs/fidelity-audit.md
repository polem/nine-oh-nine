# Fidelity audit — every sound against the electronics

Two separate questions per voice:
1. **Rust vs netlist**: does the Rust model reproduce the ngspice simulation of the netlist? Checked by the reference tests.
2. **Netlist vs machine**: does the netlist reproduce the real circuit? Limited by the 1984 scan: each read, inference and stub is listed in that voice's `*-reading.md`.

A third check compares each voice with Roland's factory oscillograms (service notes p.9, "MULTI OUT, all knobs center", with and without accent). The traces are hand-redrawn without a graticule: accent ratios, cycle counts and decay shapes are reliable, absolute volts are not.

Primary source: the 400 dpi scan of the service notes (synthxl.com copy). Board revision: late (single Q40, C9 0.33µ, R495 absent, R194 100k / C54 0.0047µ, R417 3.3k, C134 0.01µ). Status as of 2026-12-16.

## Per voice

| Voice | Rust vs ngspice | Netlist gaps that change the sound | vs p.9 oscillogram |
|---|---|---|---|
| Bass drum | rest pitch 55.9 vs 55.6 Hz, RMS within 2 % at codes 10/21/47 | R8 read on Q4's collector (Lemus: −15 V); Q9 reverse-biased up to 11.6 V without breakdown model | match: 9 cycles, sweep, spike and decay |
| Snare | RMS within 1–7 %, VCO-2 pitch 4.5 % sharp | Q40 line floating (late board); C69 +3 % (in tolerance) puts the VCOs in their 3:2 lock, as measured units are at or above 3:2; R258 unprinted (1M); 2SD1469 reverse beta 50 (sets snappy level ×2) | **rest pitch ~25 % low and tone decay ~2× slow** vs the drawing (low confidence: no graticule) |
| Low / mid / high tom | pitch within 0.3 %, RMS within 6 %; accented noise burst 1.6× high at 2–4 ms | R120 printed 47K, 4.7k used (p.9 confirms); C95/C97 swap still open | match: decay span and LT/MT/HT relative levels |
| Rim shot | resonances within 0.6 %, RMS 9 % low at 10–20 ms | output taken at IC50a (drawing routes IC50b; p.9 supports IC50a) | plausible: clipped cycles line up |
| Hand clap | tooth onsets within 0.25 ms, RMS within 2 % | R221 modelled in series (drawing shorts it, contradicting p.9); C65 0.39µ instead of the printed 0.47µ (p.9 and measured units); TM set to 0.232 (the p.11 2 Vp-p adjustment, redone at code 21, the code the sequencer sends) | match: teeth at 0 / 11.25 / 22.0 / 31.75 ms, evenly spaced as drawn |
| Hi-hat, crash, ride | envelopes within 1–3 % | real ROM samples when dumps sit in `~/.tr909/roms` (hihat.bin = C43, crash.bin = C42, ride.bin = C44), played in address order, data D2–D7 straight binary (checked on the dumps); a stand-in source otherwise; ROM clocks calibrated to the measured 30.54 kHz hi-hat read rate, cymbals by the same ratio | OH and crash decay match; the ride's decay now follows its real ROM sample |
| Noise (shared) | n/a | 31-stage LFSR, taps 13/31, ~300 kHz clock (Electric Druid) | n/a |
| Accent (all voices) | n/a | DAC codes as the v4.0 firmware writes them ([firmware-reading.md](firmware-reading.md)): BD..HT weak 10→21 and strong 21→47 with TOTAL ACCENT, RS/CP 21→47, CH weak 25→40 and strong 40→55, OH, crash and ride 32→47; RS/CP and CR/RD share a latch. Inferred: the TOTAL ACCENT knob maps linearly onto the A/D | not re-checked: p.9 does not say which accent it drew. The old fit (code 19 against 10) sits between strong without TOTAL ACCENT (21) and weak at centre (14) |

## Against recordings of real units

Two TR-909-only recordings serve as test sets (local, not in the repository): Jeff Mills, Exhibitionist Mix 3, and Perfect Circuit's TR-909 demo. Knobs were fitted per voice, then the residuals read as model candidates.

| Finding | Recording 1 | Recording 2 | Status |
|---|---|---|---|
| Kick keeps gliding after 90 ms to ~49–52 Hz; model floor 55.6 Hz | yes | yes | confirmed, with published units at 49.35 and 52.3–52.7 Hz. The floor is set by R27, R28, R59, C14 alone; the late glide has no drawn mechanism ([bd-reading.md](bd-reading.md)) |
| Snare partial ratio above the model's | 1.52–1.57 | not testable | addressed by C69 +3 % |
| Snappy noise decays faster at 2–8 kHz | yes | not testable | open: ENV5 length rests on guessed Q41 capacitances |
| Clap tail too short | yes | no, too long | not a model finding |
| Tom two-slope decay | yes | inconclusive | not reproduced by the drawn circuit or p.9; open |

## What "100 % faithful" needs

- **The TOTAL ACCENT pot taper and A/D reference**, the last unknown between the knob and the accent codes.
- **ROM dumps** of C42/C43/C44: supplied by the user for local use (not in the repository).
- **Measurements of a real unit** to settle component tolerances and the op-amp slew question; the scan gives nominal values only.
