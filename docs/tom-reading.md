# Tom schematic reading — open points

Source: TR-909 service notes (Jun 15 1984), p.11 (approximate grid: LOW TOM rows R–P, MID N–K, HIGH J–G, columns 17–26; TOM NOISE rows N–M, columns 13–16)
and the snare paragraph on p.6; output oscillograms on p.9. Refs below are the LOW TOM's unless stated.

## Read
- **One topology, three toms.** Every resistor value matches between LOW, MID and HIGH; only capacitors differ.
- **CV generator**: R113 68k / VR10 10k(B) / R112 10k divider into IC14a (follower, feedback taken after R68 1k) = VDD of
  the 4069UB IC16. IC14b sums VDD (R66 100k), C16 0.1µ via R60 2.2M and C17 0.047µ via R61 470k, feedback R64 100k,
  output via R65 1k = VSS. D15/D14 charge C16/C17 from the reset line. Zener D16 RD18JB2 across VDD/VSS.
- **Three VCOs per tom** (drawing labels VCO1, VCO3, VCO2 left to right), each: comparator (R69 100k feedback, R67 100k
  to ground, triangle in through R63 100k, reset through D13 + R62 10k), R70 100k into two paralleled IC16 inverters,
  R73 47k integrator, reset transistor Q13 (R72 1M base) in series with R71 10k across the capacitor.
- **Output paths**: each triangle → 10k (R103 / R105 / R117) → 1SS133 antiparallel pair → 2.2k → 47 Ω node → VCA emitter
  (Q19 VCO1, Q20 VCO2, Q21 VCO3): collector on that node, emitter into IC18a's virtual ground, LEVEL VR12 50k(B) as
  feedback. NOISE enters Q21's node via R114 22k.
- **Envelopes**: ENV1 C22 (D24) → Q19 via R107 470k; ENV3 C25 (D25) → Q21 via R110 470k; DECAY hold C21 (D19), drained by
  VR11 500k(B) rheostat + R111 56k, feeds ENV2 C23 through R100 100k; ENV2 → Q20 via R109 220k and → Q19 via R108 220k.
- **Q18 one-shot**: D17 charges C24 0.01µ from the reset line; C24 drives Q18's base through R101 1M; Q18 with R102 1k
  bridges R103, so VCO1 drives its shaper ~10× harder for ~10 ms after the hit.
- **Trigger**: TRIG → R93 22k / R94 10k → Q16. Q16 pulls Q15's base (R92 22k, R90 10k) and, through D18, Q17's base
  (R97 100k, R95 100k).
- **ACCENT buffer**: the accent DAC (2.54k source) into IC18b's non-inverting input; R120 4.7k to ground, R119 10k feedback,
  R118 220k to −15 V. Gain 1 + R119/R120 + R119/R118, so DAC code 47 (3.73 V) gives 12.52 V. MID R180 and HIGH R383 read 4.7K.
- **TOM NOISE** (shared): R190 22k / C161 4.7n, Sallen-Key high-pass IC27b (C51, C52 4.7n, R191 10k, R192 220k; ~720 Hz, Q≈2.3),
  IC27a inverting sum (R193 22k) of a steady path R194 and a burst VCA Q33 (C53 0.047µ, R195 1k, R199 47 on its collector).
  Its output feeds R114 / R177 / R387. Any tom's TRIG holds Q34 on through D1–D3 (R196 22k, R197 10k), shorting the
  R198/R200 junction while the gated accent lines charge C54 through D26/D44/D45. After TRIG, C54 runs down through
  R198 + R200 (100k each) into Q33's base: a noise burst of a few milliseconds on every tom hit.

| | LOW | MID | HIGH |
|---|---|---|---|
| VCO1 integrator | C18 0.022µ | C32 0.018µ | C97 0.015µ (soft) |
| VCO2 integrator | C19 0.033µ | C33 0.027µ | C102 0.022µ |
| VCO3 integrator | C20 0.012µ | C34 0.01µ (soft) | C103 0.0082µ |
| Q18 one-shot | C24 0.01µ | C38 0.0068µ | C101 0.0056µ |
| ENV1 | C22 0.22µ | C36 0.15µ | C99 0.15µ |
| ENV3 | C25 0.056µ | C39 0.056µ | C106 0.047µ |
| DECAY hold | C21 0.68µ | C35 0.47µ | C98 0.47µ |
| ENV2 | C23 0.68µ | C37 0.47µ | C100 0.47µ (soft) |

The integrator capacitors keep the same ratios in every tom: VCO1 : VCO2 : VCO3 ≈ 1 : 1.5 : 0.55, and about 1.2× from tom to tom.
That corroborates the two soft reads.

## Inferred, not read
- **The reset net D13 → R62 is not VDD.** At VCO1 the D13 cathode lands on the VDD line in all three toms, apparently
  with a junction. D32 → R88 and D33 → R89 cross that line without one. Taken literally, the comparator's inverting input
  would sit at (10·VDD + tri)/11, and with ±6.75 V trips (R69/R67 on a ±13.5 V output) the triangle would need
  11·(±6.75) − 10·2.56 = +49 V / −100 V to flip it. It could never oscillate. With the net isolated (as the snare's D62 → R275 is drawn),
  the inverting input is the triangle and the trips are ±6.75 V. The reset then works the way p.6 describes ("one input of IC37a via D62").
- **R113 / R172 / R386 return to +15 V** (bare stub at the top), giving VDD = 1.70–3.41 V over TUNE (2.56 V at mid travel).
- **Q15 and Q17 are PNP**, and their collectors are two distinct lines. Their routing around the block frame cannot be followed
  in the scan, so they were assigned by function:
  - Q15 = **reset line** (+15 V via R91 100 Ω) → D13/D32/D33, D14/D15, R72/R74/R76, D17. ENV4 depth, and so the bend
    depth, scales with this line.
  - Q17 = **accent line** (IC18b via R96 100 Ω) → D24, D25, D19, and D26 into C54. D19's anode wire runs round the DECAY box; it is taken to
    be the accent line.
- **Reset transistor pins** (Q13, Q14, Q22): unreadable. Emitter is taken on the integrator's inverting input, collector through
  R71 to the triangle. A negative triangle then drives the transistor in reverse, limited to Br·Ib ≈ 85 µA. The model does the same.
- **Q18 is NPN**, collector on R102, emitter on the shaper node. It is a boost, not the mute that p.6 describes for the snare's Q46.
- **Op-amps** (IC14, IC15, IC17, IC18, IC19, IC27) are M5218 class, as in BD. The VCA reverse beta (Br = 6) is the same model guess as in BD.
- **4069UB as a hard switch to VDD/VSS.** The p.6 "voltage-dependent resistor" is read as this: the inverter's output level
  follows its supply. Its channel resistance (~150 Ω at 5 V for the pair, against R73 47k) is neglected (<1% of pitch).

## Ambiguous reads
- **C97** "0.015µ" and **C34** "0.01µ": smudged; both fit the ratio pattern above.
- **R167** (MID, VCO2 path) reads "22K"; the five matching resistors in the other paths all read 2.2K. **22k is used, as printed**:
  it quiets MID's VCO2, and MID's ring settles at 118.3 Hz instead of 120.1 Hz with 2.2k.
- **R120** (LOW accent buffer) **reads 47K**, against 4.7K for MID R180 and HIGH R383. **Open discrepancy; 4.7k is used.**
  The p.9 oscillograms ("observed at MULTI OUT, all knobs at center") show "LT with accent" as tall as "MT, HT with accent".
  With 47k the LOW accent line would sit at 5.38 V for code 47 instead of 12.52 V. That is below code 21 with 4.7k (5.97 V),
  where LOW plays at half its accented RMS (0.66 vs 1.43 V in 10–30 ms), so LT would look about half as tall as MT and HT.
- **R79** (LOW, VCO2 comparator) is clipped to "100"; read as 100k, like R67 and R85.
- **TOM NOISE late-board notes**: "SN 426700-UP 100K" next to R194 47k and "0.0047" near IC27a are read as the change from
  serial 426700: R194 100k and C54 0.0047µ (printed 0.0022µ). **The late board is modelled.**
- **D16 / D34 / D72 "RD18JB2"** read as an 18 V zener. VDD − VSS stays under 10 V, so it never conducts; left out of the netlist.

- **TOM NOISE diodes from the idle toms**: in `spice/tom.cir` one tom is hit and the other two idle, so D2/D3 and D44/D45
  stay reverse-biased and are left out. `Toms` in Rust holds all three and ORs their TRIG and accent lines.

## Model vs reference
- **Comparator slew**: the ngspice op-amp slews at 1 V/µs, so the inverters flip 13.5 µs after a trip point. The model adds
  that delay as an overshoot past the trip point. Without it, pitch ran 0.6–1.6% sharp, and by 15 ms HIGH had drifted out of phase with the reference.
- **Q17's drive**: its base current through R97 (D18 onto Q16) caps what it can pour into the envelope capacitors, so the
  accent line ramps for the first few hundred microseconds. Rust solves for that cap each sample.
- **Q18's base drains into its lower junction**: the shaper node, or VCO1's own negative swing through the base–collector
  junction. Because of the second path, C24 falls below 0 V in both simulators: −2.1 V at 30 ms on HIGH.
- **Reset line between hits**: in ngspice it floats and drifts to about −5 V through the reset transistors' base–collector junctions.
  Rust treats it as undriven. Every diode on it is reverse-biased either way.
- **TRIG window**: the output during TRIG (0–2 ms) depends on where the free-running VCOs are when the hit lands, so it is not compared.

## Decay shape: no second slope in the circuit
A recording of a real unit shows MID with a long low tail (about −22 dB at 250 ms, −30 dB at 300 ms). The model has
one slope that steepens. Refs in this section are MID's. MID, TUNE 0.44, DECAY 0.5, LEVEL 0.5, code 10, 10 ms RMS in dB re the 2–30 ms peak:

| ms | 50 | 100 | 150 | 200 | 250 | 300 |
|---|---|---|---|---|---|---|
| ngspice | −3.8 | −9.4 | −16.0 | −25.4 | −37.5 | −52.0 |
| Rust | −3.8 | −9.5 | −15.9 | −25.3 | −37.4 | −51.9 |
| ngspice, R167 2.2k | −2.6 | −7.8 | −14.5 | −24.9 | −38.6 | −53.5 |

- **Q26 (VCO1) carries the output.** Q27 (VCO2) sits about 29 dB down, and Q28 (VCO3) is below −30 dB from 100 ms on.
- **Q26 shuts off as its base runs down.** ENV1 (C36) drains only into Q26's base. ENV2 (C37) sinks current from that base
  through R169 once it falls below it, because DECAY drains C37 to ground through R161. The base settles near the
  R168/R169-weighted mean of the two envelopes. The VCA stops when that mean reaches the junction's conduction point,
  and that cut-off makes the decay steepen.
- **The connections were re-read on the 400 dpi scan.** R169 from Q26's base to the ENV2 line, R161 from C35 to C37,
  VR14 wired as a rheostat into R171, and D29/D30/D43 on the accent line are all as modelled. A second, independent
  reading agrees.
- **VCO2 cannot supply the tail.** With R167 at 2.2k, VCO2 rises by 17 dB, but ENV2 gates it, so the tail still collapses.
  The VCO triangles keep a constant amplitude: only the VCAs shape the decay.
- **TOM NOISE cannot supply it either.** With the noise generator running, the envelope is unchanged to 0.1 dB.
  ENV3 parks below Q28's conduction point.
- **The p.9 MT/HT trace shows no long tail.** Its peak-to-peak span, in dB, falls at a steady, then steepening rate:
  about 0.11, 0.12, then 0.18 dB per pixel. It reaches the line-width floor (about −25 dB) with no flattening.
- **What is left lies outside the schematic.** Candidates are the recording chain (it already puts the BD click 11 dB
  above the model at 75 ms), the tantalum envelope capacitors' dielectric absorption, and the VCA transistors' I_S / B_R.
  The last two set how long the base stays above conduction. The scan gives no value for them.

Reference numbers (TUNE 0.5, LEVEL 0.5, DECAY 0.5, accent DAC code 47, NOISE held at 7.5 V, 201 ms settle before the hit):

| | ngspice | Rust |
|---|---|---|
| VCO1 rest, LOW / MID / HIGH | 90.99 / 111.08 / 133.13 Hz | 91.13 / 111.26 / 133.35 Hz |
| VCO1 at 10 ms, LOW / MID / HIGH | 115.01 / 142.76 / 168.42 Hz | 115.13 / 143.18 / 168.93 Hz |
| LOW VCO1 at 40 / 150 ms | 104.45 / 96.34 Hz | 104.66 / 96.55 Hz |
| Output zero-crossing rate 100–200 ms, LOW / MID / HIGH | 96.76 / 118.28 / 140.93 Hz | 96.95 / 118.53 / 141.28 Hz |
| LOW rms 2–10 / 10–30 / 30–100 / 100–200 ms | 1.701 / 1.432 / 1.249 / 0.690 V | 1.762 / 1.471 / 1.283 / 0.696 V |
| MID rms 2–10 / 10–30 / 30–100 / 100–200 ms | 1.560 / 1.488 / 0.929 / 0.363 V | 1.601 / 1.521 / 0.947 / 0.367 V |
| HIGH rms 2–10 / 10–30 / 30–100 / 100–200 ms | 1.571 / 1.510 / 1.045 / 0.450 V | 1.634 / 1.554 / 1.057 / 0.459 V |
| LOW, DECAY 0, rms 30–100 / 100–200 / 200–300 ms | 0.945 / 0.357 / 0.089 V | 0.970 / 0.360 / 0.090 V |
| Output peak, LOW / MID / HIGH | 3.09 / 3.07 / 3.36 V | 3.13 / 3.18 / 3.47 V |
| LOW rms 10–30 ms at code 10 / 21 / 47 | 0.267 / 0.660 / 1.432 V | 0.280 / 0.678 / 1.471 V |

At codes 10 and 21 every window of every tom agrees within 6 %, the model running hot as at code 47.

Waveform correlation, Rust against ngspice, 2–10 / 10–30 / 30–100 ms: MID 1.000 / 0.998 / 0.991, HIGH 0.999 / 0.992 / 0.977,
LOW 0.960 / 0.959 / 0.916. LOW's Rust waveform leads by 9 samples at 2–10 ms and 27 at 30–100 ms; shifted back it correlates 0.98–0.99.

TOM NOISE burst, LOW, rms of (noise on − noise off) at the output, two ngspice seeds against Rust:

| window | code 10, ngspice | code 10, Rust | code 47, ngspice | code 47, Rust |
|---|---|---|---|---|
| 2–4 ms | 0.037 / 0.045 V | 0.037 V | 0.308 / 0.396 V | 0.516 V |
| 4–6 ms | 0.018 / 0.023 V | 0.019 V | 0.193 / 0.145 V | 0.166 V |
| 10–30 ms | 0.0074 / 0.0059 V | 0.0070 V | 0.029 / 0.031 V | 0.031 V |

The accented burst runs 30–70 % hot in Rust over its first 2 ms; past 4 ms it is within seed spread.
