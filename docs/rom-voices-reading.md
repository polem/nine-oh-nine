# Hi-hat, crash, ride schematic reading

Source: TR-909 service notes (Jun 15 1984), p.11 voicing board (HI-HAT grid B–F/5–9, CRASH B–F/10–18, RIDE B–F/18–24), p.5 text and hi-hat block diagram, p.9 oscillograms. Later boards are modelled (the serial-number notes drawn on p.11), as for the rim shot.

## Glyphs
- `ттт` is ground. The T-bar with a dot is **+5 V**: ROM pin 28 (VCC) and the 4174 /R pins end in it, and p.11 labels the same glyph "+5V" beside C129. Arrows are ±15 V.
- So R450, R452, Q73's emitter, R428, R433, and (drawn upside down) R489, R490, R429, R434 and the + inputs of IC67a, IC52b, IC52a all sit at +5 V.

## ROM clocks (1)
All three are a two-gate 4011UB astable, then a 4013 toggle that halves it. Supply +5 V.
| Voice | gates | timing R (output → node X) | C (second gate → X) | input R (X → first gate) |
|---|---|---|---|---|
| Hi-hat | IC72c/d | R492 12k | C160 470p polystyrene | R493 33k |
| Crash | IC59c/b | R443 6.8k + VR25 10k(B) rheostat (TUNE) | C131 470p | R442 10k (33k before SN 392600) |
| Ride | IC57b/c | R441 6.8k + VR27 10k(B) rheostat (TUNE) | C130 470p | R440 10k (33k before SN 392600) |

- The second gate is a NAND enabled by RUN (IC72a output, IC59d, IC57a); RUN low stops the clock.
- IC73b / IC60a / IC56a divide by two: their Q clocks the address counter on its falling edge and drives ROM CE (pin 22). IC73a / IC60b / IC56b toggle on the other gate's edge; NAND IC72b / IC59a / IC57d of the two Qs clocks the 4174 latch. One ROM sample per two oscillator periods.
- TRIG is differentiated (C159 100p / R491 100k hi-hat, C50 / R189 crash, C40 / R188 ride) into a ~10 µs pulse that resets the counters and flip-flops: playback restarts on every hit.
- Frequency, from `spice/rom_clock.cir`: gates are switches at VDD/2 with 455 Ω outputs (the TC4069UB IOL figure the snare already uses), 5 pF inputs and clamp diodes, the second gate following the first's logic state. (With both gates as continuous functions of their input nodes, ngspice finds an analog stall of ~1 µs at every edge, about 10 % on the period; propagation delay prevents it in real gates.)

| | ideal astable | ROM clock used | ROM played |
|---|---|---|---|
| Hi-hat | 76.06 kHz | 30.54 kHz | closed 268 ms, open 805 ms |
| Crash / ride, TUNE 0 / 0.5 / 1 | 57.88 / 80.49 / 134.16 kHz | 23.2 / 32.3 / 53.9 kHz | 1.41 / 1.01 / 0.61 s |

  The ideal astable runs fast: p.5 says "about 60 kHz" for the hi-hat oscillator, and the hi-hat ROM read rate measured on recordings of a real 909 is 30 540 Hz (eh2k/squares-and-circles, `app/DRUMKITS/TR-909/README.md`). The hi-hat clock is set to that measurement, and the cymbal clocks are slowed by the same ratio (0.803), since all three use the same 4011UB astable. One measurement for the cymbals gives ~34 450 Hz at an unknown TUNE position, consistent with TUNE a little above centre.

## Address counters and ROM wiring (1)
HN61256P pinout (Hitachi IC Memories Data Book 1985, p.226): A0–A14 = pins 10, 9, 8, 7, 6, 5, 4, 3, 25, 24, 21, 20, 23, 2, 27; CS 26, CE 22; D0–D5 = 11, 12, 13, 15, 16, 17. Counter bit k (c0 = first stage) drives:

| counter bit | c0 | c1 | c2 | c3 | c4 | c5 | c6 | c7 | c8 | c9 | c10 | c11 | c12 | c13 | c14 | c15 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Hi-hat (IC71 4040 Q1–Q12, IC70 4520 Q1–Q3), ROM pin | 10 | 9 | 20 | 21 | 23 | 24 | 7 | 6 | 8 | 5 | 4 | 25 | 3 | 27* | 2* | – |
| chip address bit | A0 | A1 | A11 | A10 | A12 | A9 | A3 | A4 | A2 | A5 | A6 | A8 | A7 | A14 | A13 | – |
| Crash (IC61 4040, IC58a 4520 Q1–Q4) | same as hi-hat ||||||||||||||| CS |
| Ride (IC58b 4520 Q1–Q4 first, then IC55 4040), ROM pin | 8 | 20 | 9 | 10 | 21 | 7 | 6 | 23 | 25 | 2 | 24 | 4 | 5 | 3 | 27 | 26 (CS) |
| chip address bit | A2 | A11 | A1 | A0 | A10 | A3 | A4 | A12 | A8 | A13 | A9 | A6 | A5 | A7 | A14 | CS |

\* Hi-hat c13 and c14 reach pins 27 and 2 through diode ORs D199/D196 and D198/D197 with CLOSED/OPEN (R487, R486 10k pull-downs).

- **Hi-hat**: IC72a NAND of c13 and (c14 OR CLOSED) is RUN/STOP, which also drives CS. OPEN plays counter 0x0000–0x5FFF and stops at 0x6000; CLOSED forces c13 = c14 = 1 and stops at counter 0x2000, i.e. counter values 0x6000–0x7FFF. This is the p.5 address table, in counter bits.
- **Crash, ride**: c15 is CS and, inverted (IC59d / IC57a), RUN. Each plays the whole ROM, 32768 samples, and stops at counter 0x8000.
- **Superseded by real dumps.** Dumps of C42/C43/C44 (32 KiB each, as named in MAME sets) play coherently only when read in plain address order: the crash and ride envelopes decay over the 32 KiB and the closed hat restarts at 0x6000 (RMS per 2048 samples, hi-hat: 8.7 … 1.6, then 11.7, 9.5, 2.4, 0.5). Read through the table above they stay flat. So whatever the pin reading, counter bit k reaches the sample's address bit k; the table above is a misreading (the pinout used to read the drawing does not match how the dumps index the samples). `Roms::load` plays `data[counter]`.

## 6-bit DAC (2)
- Latch IC68 / IC63 / IC53 (40174, +5 V). ROM D0–D5 (pins 11, 12, 13, 15, 16, 17) go to latch inputs 14, 13, 11, 6, 4, 3, whose outputs 15, 12, 10, 7, 5, 2 feed rows 5, 3, 1, 2, 4, 6 of RA9 / RA10 / RA12 (RM0621). Same for all three voices.
- RM0621 legend (p.11, grid A-B/2-3): R = 5k, rows R, 2R, 4R, 8R, 16R, 32R from the top. The accent DACs confirm that drawn row order is weight order: the CPU bus bits D6…D1 reach rows R…32R in order (CN1, IC2–IC9).
- **Superseded by real dumps.** In the dumps the samples occupy D2–D7 (D0/D1 are always 0 on the crash and ride). Straight binary (D2 = LSB … D7 = MSB) is the smoothest decoding of the crash among all 720 bit orders (normalised step energy 0.71, vs 0.94 for the 2, 8, 32, 16, 4, 1 reading above); the hats and ride are too noise-like for that test and are decoded the same way, the latch wiring being the same for all three. DAC output = 5 V · code/63 behind 5k/1.96875 = 2.54 kΩ (ACCENT_DAC_OHMS); the 4174 output resistance is not modelled.
- RA9 → C157 10µ → R482 22 Ω to ground (crash: C127, R431 22; ride: C128, R438 22): the 22 Ω keeps the VCA transistor's Vce within ±21 mV.

## Envelopes, anti-log converter and VCA (3)
- **VCA**: Q85 / Q71 / Q69 (2SC2603, marked (s)) is a saturated transistor between the 22 Ω node and the virtual ground of IC67b / IC51b / IC51a (R483 / R425 / R424 47k): a "voltage-controlled potentiometer" (p.5) whose conductance is about its base current · βFβR/(βF+βR) / VT. Emitter on the signal side, as the rim shot's Q65.
- **Anti-log converter**: IC67a / IC52b / IC52a (+ input at +5 V, C156 / C126 / C125 1000p) forces the left transistor of the dual PNP Q84 / Q70 / Q68 (2SA798) to sink the envelope current; the right transistor's collector current, the VCA base current (via R485 10k on the hi-hat), is that current times exp((Vb_left − Vb_right)/VT). Right base: R490 / R429 / R434 100 Ω to +5 V.
- **Left base** (sets the gain in dB): R489 150 / R428 220 / R433 220 to +5 V, R481 / R426 / R435 4.7k from ACC (the voice's accent DAC), R488 / R427 / R437 2.2k from RUN. While RUN is high the accent DAC sets the gain: full code is 0 dB, code 0 is −32 dB (hi-hat) and −45 dB (cymbals). When playback stops RUN drops to 0 V and mutes the voice (−110 dB).
- **Hi-hat envelope**: C135 1µ/50.
  - Charge paths: always R452 100k + VR23 1M(A) (OH DECAY) from +5 V. With CLOSED high, Q72 (R447 22k, R448 10k) pulls Q73's base (R449 22k, R450 10k) low and Q73 (PNP) adds R451 10k + VR21 100k(B) (CH DECAY) from +5 V.
  - Q74 (R454 22k from TRIG, R455 10k) empties C135 during the 2 ms TRIG.
  - R453 220k from C135 into IC67a: envelope current (5 V − V_C135)/220k, 22.7 µA at the hit, then an exponential decay with τ = C135·(R452+VR23) open and C135·((R452+VR23) ∥ (R451+VR21)) closed: 0.1–1.1 s and 9.1–100 ms.
- **Cymbal envelope**: counter bits c9–c14 (c14 the MSB) drive RA11 / RA13 (RM0621) into R432 270k (crash) / R439 470k (ride). The envelope current (5 V − 5 V·(counter≫9)/63)/(R + 2.54k) falls in 64 steps of 512 samples, linearly from 18.3 µA (crash) / 10.6 µA (ride) to zero at the last step. This is p.5's "use of ROM addresses as the envelope data".

## Output filters and level (4)
- Two unity-gain Sallen-Key low-passes with emitter followers (2SC2603, emitter 10k to −15 V):
  - hi-hat R480 / R475 5.6k, C148 1200p (to Q80's emitter), C149 1000p; R477 / R479 5.6k, C150 2700p (to Q81's emitter), C151 390p;
  - crash R456 / R457, C136, C137, Q75; R459 / R461, C138, C139, Q76, same values;
  - ride R462 / R463, C144, C145, Q77; R465 / R467, C146, C147, Q78, same values.
  - 25.9 kHz Q 0.55, then 27.7 kHz Q 1.32: the reconstruction filter for the ROM steps.
- Coupling into the LEVEL amplifier: C134 → R444 22k → IC65b, LEVEL VR22 50k(B) as feedback (hi-hat); C132 10µ / R445 22k / IC65a / VR24 (crash); C133 10µ / R446 22k / IC64a / VR26 (ride). **C134 is 0.01µ from SN 415300** (10µ before): a 723 Hz high-pass on the hi-hat.

## Model choices
- The ROM steps are averaged over each of four substeps per audio sample, which is where the VCA stage runs; the rest of the chain runs at the audio rate.
- The VCA transimpedance amplifier (IC67b / IC51b / IC51a) works at a noise gain of ~160, so its op-amp's gain-bandwidth matters: Rust solves it with the netlists' M5218 macro-model.
- Q73, Q74 and the VCA transistor use the Ebers–Moll equations with the netlists' transistor parameters (2SC2603 βF 300, βR 6; 2SA1115 βF 250, βR 1). βR sets the VCA conductance.
- R453 also charges C135 from IC67a's +5 V summing node: τ open = C135·((R452+VR23) ∥ R453).
- The anti-log loops (IC67a, IC52a/b) are taken as instantaneous. The netlists' PNP Early voltage (80 V) is applied as a fixed ratio, because the right transistor works at Vec ≈ 5 V and the left at ≈ VBE.
- Without a ROM dump, the stand-in synth feeds the same DAC codes, so envelope, accent, VCA, filters and timing are the real circuit.

## ngspice versus Rust
A 3 kHz tone quantised to the DAC, one code per ROM clock, LEVEL 0.5, decays at 0.5. Rust plays it from ROM images written through the wiring tables above (`tests/rom_voice_reference.rs`).

| RMS, V | ngspice | Rust |
|---|---|---|
| closed hat, accent 5 V: 0.5–2 / 9–29 / 59–119 / 119–219 ms | 3.664 / 2.555 / 0.541 / 0.097 | 3.700 / 2.582 / 0.550 / 0.099 |
| open hat: 0.5–2 / 59–119 / 239–299 ms | 3.661 / 1.799 / 0.337 | 3.701 / 1.823 / 0.344 |
| closed hat, accent 2.5 V: 0.5–2 / 9–29 ms | 0.700 / 0.459 | 0.711 / 0.467 |
| crash: 0.5–5 / 49–199 / 199–499 / 499–799 / 799–899 ms | 3.179 / 2.772 / 1.968 / 0.808 / 0.034 | 3.205 / 2.796 / 1.990 / 0.821 / 0.036 |
| ride: 0.5–5 / 49–199 / 499–799 ms | 1.967 / 1.699 / 0.475 | 1.989 / 1.720 / 0.484 |
| crash, accent 2.5 V: 0.5–5 / 49–199 ms | 0.277 / 0.237 | 0.282 / 0.240 |

ROM clocks: Rust's astable integration is within 0.05 % of `rom_clock.cir`.

## ROM dumps
Not included and never downloaded. Put your own 32 KiB dumps, read in chip address order, at `~/.tr909/roms/{hihat,crash,ride}.bin` (or set `TR909_ROMS`). Without them each voice plays a **stand-in that is not the 909 sound**: six detuned square waves mixed with the NOISE net through two one-pole high-passes, clocked at the voice's ROM clock and written to the DAC as 6-bit codes.

## Still uncertain
- 4011UB threshold, drive and delays move the clock: the ideal model gives 76 kHz where p.5 says about 60 kHz. The clocks are calibrated on one measured read rate rather than on a gate model; the same ratio for the cymbal astables is an assumption.
- Polarity of Q84's and Q85's arrows is not legible; 2SA798 is a PNP pair by its JIS prefix, and only that reading gives a working loop with the +5 V reference.
- The data-bit order is settled on the crash dump only (see above); hats and ride follow by the shared latch wiring.
- βR of the VCA transistor, and the M5218's gain-bandwidth, scale the whole voice level.
- The 4174 outputs' resistance (~455 Ω) would make the DAC weights slightly non-binary; not modelled.
- Lemus (`model.md`, AGPL, cross-check only) also models the cymbal clocks as 4011UB astables and reports crash/ride t−20 of 690/555 ms at TUNE 0.5, consistent with the clocks below.
