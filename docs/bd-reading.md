# BD schematic reading

Source: TR-909 service notes (Jun 15 1984), page 11, grid K–N / 6–13. Primary read: the 400 dpi scan, where
every value and most transistor arrows are legible; the older 2100 px scan was used first and agrees on values.
Second reading: Lemus ro-drums-909-v0.2.14 bd.cir, used only to cross-check connections (table below).

## Board revision
The late board throughout:
- **C9 0.33 µF** (from SN 381500; 0.22 µF before).
- **R495 150k absent**: the scan marks it "SN UP to 371499 SURFACE MOUNTED".
- **C500** sits on the multi-jack board after IC11a's output. The model stops at IC11a's output (the voice's
  connector), so C500, R500–R502 and the jack load are outside it.

## Read from the scan
- **Trigger front end.** TRIG through R1 22k / R2 10k into Q1, an NPN printed "D1" next to its "Q1" label.
  Q1's collector (n1) is pulled up through D4 from the R4 47k / R3 100k chain off +15 V; R11 4.7k / C6 0.0022 µ
  hang on D4's anode.
- **Q2 is a PNP.** Its emitter is on +15 V, its base at the R4/R3 junction, and its collector (n2) has R19 2.2k
  to ground. n2 feeds D7/R21 (ENV3), D6/R20 (the C7 timer) and R5 (Q8's base).
- **Reset.** C1 0.068 µ couples n1 to PNP Q7's base, with R12 100k and R13 47k to +15 V. Q7's collector drives
  NPN Q11 through R47 330k. Q11 puts R51 2.2k across C14, emitter on the integrator's input. Q7 also feeds
  R48 22k / D12 into IC13b's + input.
- **Accent.** IC11b is non-inverting: R38 4.7k to ground, R37 10k feedback, so ×3.13 from the DAC.
  - PNP Q5 (R39 1M base-emitter) is switched on through R34 100k / D5 to n1. It charges ENV2 through R41 22k.
  - PNP Q4 (R33 1M) is switched on through R32 47k by NPN Q3, whose base sees C7 0.033 µ through R18 470k
    (R17 470k to ground). C7 is charged from n2 through D6 / R20 6.8k.
- **ENV1.** Q4's collector feeds R35 1.8k into a junction. D9 goes from there to C8. D8 goes into the
  R36 47k (+15 V, up-arrow) / R22 10k divider.
- **Click.**
  - Q8 is a PNP: emitter on +15 V, R6 22k base-emitter (up-arrow above R6, partly behind the TUNE box), R5
    from n2. Q8 is on at rest and lets go while n2 is high; its collector carries R14 22k and C5 0.0068 µ.
  - C2 0.0033 µ / R7 100k feed the R15 100k / R16 39k / C4 100p / C3 0.0047 µ Sallen-Key around NPN Q9.
  - **R8 10k returns to Q4's collector**, with a junction dot on the line from Q4 to R35. The old reading
    (−15 V) was an inference.
- **VCAs.** Q12 and Q6 (2SC2603 "(S)") have the emitter arrow on the side facing IC11a. So the collector is
  on the 47 Ω node (R43 / R55) and the emitter goes into the virtual ground. The old model had them reversed.
- **Q10 is a PNP** with its emitter to ground. **R27 1.5M goes to +15 V** (up-arrow).

## Lemus cross-check (Lemus ro-drums-909-v0.2.14 bd.cir), part by part

| Part | Scan (this model) | Lemus | Settled by |
|---|---|---|---|
| Q2 | PNP, emitter +15, collector n2, R19 to ground | same | agree |
| R5 source | n2 | n2 | agree (repo had n1) |
| Q8, R6 | PNP, R6 to +15 | same | agree (repo had NPN follower, R6 to ground) |
| IC11b | ×(1 + R37/R38) | same | agree |
| Q5 / R34 / D5 | gated by n1 | same | agree |
| Q3 / Q4 / C7 / D6 / R20 | hold timer from n2 | same | agree |
| D8 / R36 / R22 | D8 into divider, R36 to +15 | same | agree |
| Q7 / C1 / R12 / R13 | PNP kicked by n1 | same | agree |
| Q11 / R47 / R51 | NPN, R51 across C14 | same | agree |
| R48 / D12 | into IC13b + | same | agree |
| Q10 | PNP, emitter to ground | same | agree |
| Q12, Q6 | collector on the 47 Ω node | same | agree (repo had them reversed) |
| R27 | +15 V | +15 V | agree |
| **R8** | **to Q4's collector (junction dot)** | to −15 V | **scan**. Lemus's "click 4.5 dB strong, unidentified factor" may be this |
| C8, R44, C14, R27 values | printed: 0.33 µ, 22k, 0.033 µ, 1.5M | fitted to a unit: 0.40 µ, 36k, +3.6 %, +6 % | printed values kept |
| IC1 output resistance | not modelled | 600 Ω stand-in | not adopted (no source) |
| Q6/Q12 reverse beta | 6 | 6.5 (fitted) | kept 6 |
| C500 / jack load | outside the model | modelled | out of scope |

## Inferred, not read
- **Device models.** 2SC2603 / 2SA1115 / 1SS133 parameters are generic. The VCA gain hangs on the reverse
  beta (Br = 6).
- **IC12a/b and IC13a/b** are modelled as M5218 op-amps.
- **Q6's arrow** is less sharp than Q12's. It is taken to match Q12.
- **Q9 never conducts.** With R8 on Q4's collector, ngspice keeps Q9's emitter at or above its base through
  the hit (b−e ≤ 10 mV). The Q8 pulse reaches the mix only through C3. During the hold, Q9's base-emitter is
  reverse biased by the accent level: about 5 V at code 21, 11.6 V at code 47. That is beyond a typical 5 V
  V_EBO. The models have no breakdown, so a real unit may clamp there.

## Behaviour from the netlist (ngspice, code 21, TUNE 0.5, DECAY 0.75)
- **TRIG.** Q1 holds n1 low and Q2 lifts n2 to 14.9 V. Q7 conducts for exactly TRIG, because C1 charges
  only to ~3.5 V through R12. That holds the VCO at zero with the comparator high.
- **At TRIG end.** C1 lifts n1 to ~11.3 V at once, which closes Q5 and Q7. The ramp restarts upwards. n2 stays
  high until C6 charges, about 0.3 ms, then falls by 2.7 ms.
- **The hold.** C7 holds Q3/Q4 on for ~50 ms, keeping Q4's collector (ENV1 drive, R8's return) at the accent
  level. Q4 lets go between 50 and 60 ms. The line then floats with C11's charge and drains through D8/D9 over
  hundreds of ms.
- **Initial state.** The run starts from the DC operating point. A `uic` start fires a power-on hit, because n1
  starts at 0 V.

## Rust model vs the netlist
| | ngspice | Rust |
|---|---|---|
| Rest pitch (99 ms) | 55.6 Hz | 55.9 Hz |
| Pitch at 9 ms | 125.0 Hz | 127.7 Hz |
| RMS 3–99 ms, code 10 / 21 / 47 | 0.2605 / 0.6129 / 1.4607 V | 0.2601 / 0.6221 / 1.4877 V |
| RMS windows, ATTACK 0, code 21 | 0.7718 / 0.5557 / 0.2139 V | 0.7690 / 0.5694 / 0.2188 V |

The ATTACK 0 windows are 3–9, 29–99 and 99–299 ms.

Accent steps (3–99 ms):
- Code 10 → 21: +7.4 dB.
- Code 21 → 47: +7.5 dB, or +6.7 dB over 29–99 ms. For comparison, Lemus reports +6.3 dB on their model and
  +6.7 dB on a real unit.

Simplifications in the Rust model, each checked against the run above:
- **Q1/Q7 gate.** Q1 and Q7 act as switches tied to TRIG, and D4's anode starts its C6 recharge from the
  diode drop.
- **n2 node.** n2 is solved from Q2's beta-limited current into R19, D6/R20, D7/R21 and R5. These diodes use
  a fixed drop.
- **Hold timer.** Q3 and Q4 are exponential junctions, so their release follows C7's decay.
- **ENV1 junction.** The R35 junction is solved with exponential D8/D9. R11 is neglected next to R3.
- **Q8 and Q9.** Q8 is a switch: on, C5 is pinned at the rail. Q9 is left out.

## Click level
The settled, noise-free output starts with a negative spike: −1.6 V at code 21, −5.2 V at code 47, against a
body of ~1 V / ~2.3 V peak. Most of it is Q4's collector stepping to the accent level, through R8, C11 and R44,
into the attack VCA.

The factory oscillogram on page 9 ("with accent", MULTI OUT, knobs centred) shows the same: a negative spike
ahead of the body, and the body roughly 3× its "w/o accent" level.

## Rest pitch and the glide against a real unit
A real 909 recording, fitted at TUNE ≈ 0.71 / DECAY ≈ 0.70 / code 10, glides 133 → 100 → 72 → 60 → 55 → 51 → 49 Hz
at 10/20/40/60/90/130/180 ms (dominant partial of an averaged hit). ngspice gives 123 / 89 / 59 / 56.4 / 55.7 /
55.7 / 55.7 Hz by zero crossings, and Rust 126 / 91 / 61 / 57.3 / 56.0 / 55.9 / 55.9 Hz.

- **The early sweep depends on the estimator.** Read as a spectral peak (60 Hz high-pass, Hann window), the ngspice
  hit gives:
  - 40 ms window: 152 / 118 / 75 / 60 / 56 / 55.5 / 55.7 Hz.
  - 80 ms window: 103 / 88 / 73 / 62 / 56 / 55.7 / 55.7 Hz.
  Only 40–90 ms is stable across estimators, and it agrees with the recording there. The 10–20 ms points can't be
  compared without the recording's analysis window.
- **The floor is a real gap.** As drawn, the rest pitch does not depend on TUNE:
  f = (15 V · R28/R27) / (4 · R59 · C14 · V_sat · R50/(R49 + R50)). With the printed values it is 55.6 Hz, and the
  recording (49 Hz at 180 ms) and published units (49.35, 52.3–52.7 Hz) all sit below it. Lemus's printed-value
  model is +5.2 Hz high too, closed by fitting C14 and R27.
- **The late fall is a real gap.** The real pitch keeps falling over 90–180 ms (55 → 51 → 49 Hz). The model is flat
  from 90 ms with every estimator.
  - ENV3 is at 0.04 V by then: its time constant at TUNE 0.71 is C9 · ((R57 + VR2) ‖ R26) ≈ 14 ms, and 29 ms at
    full VR2.
  - Nothing in the drawn ENV3 / IC12 / IC13 path has the longer time constant the fall needs.
- **No misread found.** Re-read on the 400 dpi scan:
  - D7, R21 2.2k, C9 0.33 µ (tantalum, circled T), R57 22k, VR2 100k(A) as a rheostat (wiper tied to its top end).
  - R26 330k, R27 1.5M to +15 V, R28 150k, R25 100k.
  - IC12b with R29/R30/R31 100k and Q10.
  - R59 47k, C14 0.033 µ, Q11/R51, R48/D12, and R49 100k / R50 47k on IC13b's + input, with the ramp on its − input.
  The T1/T2/T3 waveforms under the BD belong to the next voice (F1–F3), not the BD.
- **Checked in ngspice, not adopted:**
  - 3 % dielectric absorption on C9 (two R-C branches, τ 100 ms and 1 s) moves no pitch point by more than 0.3 Hz.
    C9 sits near its peak for only a few ms, so the branches barely charge.
  - A ±14.2 V comparator swing instead of ±13.5 V lowers the floor by 5 % (52.9 Hz) but 10/20/40 ms by 10/10/7 %.
    That moves the sweep more than the floor, which is the wrong shape. It is also an op-amp parameter, not a
    schematic fact.

## Floor: printed values kept (review decision)
Two recordings and two published units all sit below the model's 55.6 Hz floor (49–52.7 Hz). The printed values stay. Unlike the snare's C69 (+3 %, which moves the VCOs into a distinct 3:2-lock regime), the floor is a continuous value: any point from 49 to 56 Hz is "in tolerance", so picking one calibrates to a unit. A static offset would also fix the wrong gap: recording 1 already agrees with the model at 60–90 ms (55 Hz) and only reaches 49 Hz by 180 ms through a slow mechanism the schematic does not show. If a per-unit trim is ever wanted, R27 is the part: it scales only the bias current, so R27 +5 % gives ≈ 52.9 Hz while moving the early sweep by ≈ 2 % (estimate). C14 would scale every point of the sweep.
