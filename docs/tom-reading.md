# Tom schematic reading — open points

Source: TR-909 service notes (Jun 15 1984), p.11 (approximate grid: LOW TOM rows R–P, MID N–K, HIGH J–G, columns 17–26; TOM NOISE rows N–M, columns 13–16)
and the snare paragraph on p.6. Refs below are the LOW TOM's unless stated.

## Read
- **One topology, three toms.** Every resistor value matches between LOW, MID and HIGH; only capacitors differ.
- **CV generator**: R113 68k / VR10 10k(B) / R112 10k divider into IC14a (follower, feedback taken after R68 1k) = VDD of
  the 4069UB IC16. IC14b sums VDD (R66 100k), C16 0.1µ via R60 2.2M and C17 0.047µ via R61 470k, feedback R64 100k,
  output via R65 1k = VSS. D15/D14 charge C16/C17 from the reset line. Zener D16 RD18JB2 across VDD/VSS.
- **Three VCOs per tom** (drawing labels VCO1, VCO3, VCO2 left to right), each: comparator (R69 100k feedback, R67 100k
  to ground, triangle in through R63 100k, reset through D13 + R62 10k), R70 100k into two paralleled IC16 inverters,
  R73 47k integrator, reset transistor Q13 (R72 1M base) with R71 10k across the capacitor.
- **Output paths**: each triangle → 10k (R103 / R105 / R117) → 1SS133 antiparallel pair → 2.2k → 47 Ω node → VCA emitter
  (Q19 VCO1, Q20 VCO2, Q21 VCO3), collectors into IC18a, LEVEL VR12 50k(B) as feedback. NOISE enters Q21's node via R114 22k.
- **Envelopes**: ENV1 C22 (D24) → Q19 via R107 470k; ENV3 C25 (D25) → Q21 via R110 470k; DECAY hold C21 (D19), drained by
  VR11 500k(B) rheostat + R111 56k, feeds ENV2 C23 through R100 100k; ENV2 → Q20 via R109 220k and → Q19 via R108 220k.
- **Q18 one-shot**: D17 charges C24 0.01µ from the reset line; C24 drives Q18's base through R101 1M; Q18 with R102 1k
  bridges R103, so VCO1 drives its shaper ~10× harder for ~10 ms after the hit.
- **Trigger**: TRIG → R93 22k / R94 10k → Q16. Q16 pulls Q15's base (R92 22k, R90 10k) and, through D18, Q17's base
  (R97 100k, R95 100k).
- **TOM NOISE** (shared): R190 22k / C161 4.7n, Sallen-Key high-pass IC27b (C51, C52 4.7n, R191 10k, R192 220k; ~720 Hz, Q≈2.3),
  IC27a inverting sum (R194 47k, R193 22k) whose output feeds R114 / R177 / R387.

| | LOW | MID | HIGH |
|---|---|---|---|
| VCO1 integrator | C18 0.022µ | C32 0.018µ | C97 0.015µ (soft) |
| VCO2 integrator | C19 0.033µ | C33 0.027µ | C102 0.022µ |
| VCO3 integrator | C20 0.012µ | C34 0.01µ (soft) | C103 0.0082µ |
| Q18 one-shot | C24 0.01µ | C38 0.0068µ | C101 0.0056µ |
| ENV1 | C22 0.22µ | C36 0.15µ | C99 0.15µ |
| ENV3 | C25 0.056µ | C39 0.056µ | C106 0.047µ |
| DECAY hold | C21 0.68µ | C35 0.47µ | C98 0.47µ |
| ENV2 | C23 0.68µ | C37 0.47µ | unnumbered 0.47µ (soft) |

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
  - Q17 = **accent line** (ACCENT via R96 100 Ω) → D24, D25, D19. D19's anode wire runs round the DECAY box; it is taken to
    be the accent line.
- **Reset transistor pins** (Q13, Q14, Q22): unreadable. Collector is taken on the integrator's inverting input. With a positive
  triangle the transistor then runs in reverse, so in reverse the reset is limited to Br·Ib ≈ 85 µA. The model does the same.
- **Q18 is NPN**, collector on R102, emitter on the shaper node. It is a boost, not the mute that p.6 describes for the snare's Q46.
- **Op-amps** (IC14, IC15, IC17, IC18, IC19, IC27) are M5218 class, as in BD. The VCA reverse beta (Br = 6) is the same model guess as in BD.
- **4069UB as a hard switch to VDD/VSS.** The p.6 "voltage-dependent resistor" is read as this: the inverter's output level
  follows its supply. Its channel resistance (~150 Ω at 5 V for the pair, against R73 47k) is neglected (<1% of pitch).

## Ambiguous reads
- **C97** "0.015µ" and **C34** "0.01µ": smudged; both fit the ratio pattern above.
- **R167** (MID, VCO2 path) reads "22K"; the five matching resistors in the other paths all read 2.2K. **2.2k is used.**
- **R79** (LOW, VCO2 comparator) is clipped to "100"; read as 100k, like R67 and R85.
- **TOM NOISE "0.0047"** next to IC27a: placed across R193 (1.5 kHz low-pass). The note "SN 426700-UP 100K" sits next to
  R194 47k. It probably means R194 becomes 100k from serial 426700, which would halve the noise bleed. 47k is modelled.
- **D16 / D34 / D72 "RD18JB2"** read as an 18 V zener. VDD − VSS stays under 10 V, so it never conducts.

## Stubbed (not yet traced)
- **ACCENT level** (IC18b, R118 220k, R119 10k, R120 47k): a DC `vacc` in spice. In Rust, `accent_volts` sits on Q17's line
  during TRIG, the way BD applies it.
- **TOM NOISE burst gate** Q33/Q34 (D1–D3, D26, D44, D45, C54 0.0022µ, R196–R200, C53 0.047µ, R195 1k, R199 47) is **off**.
  Its six diodes are OR-ed from nets not traced, partly from the other toms, and a single `Tom` only sees its own trigger.
  Only the ungated R194 path remains, so noise sits about 29 dB under the body (~48 mV rms in 3–30 ms).
  Each `Tom` runs its own copy of the shared filter.

## Model vs reference
- **Comparator slew**: the ngspice op-amp slews at 1 V/µs, so the inverters flip 13.5 µs after a trip point. The model adds
  that delay as an overshoot past the trip point. Without it, pitch ran 0.6–1.6% sharp, and by 15 ms HIGH had drifted out of phase with the reference.
- **Q18's base drains into its lower junction**: the shaper node, or VCO1's own negative swing through the base–collector
  junction. Because of the second path, C24 falls below 0 V in both simulators: −2.1 V at 30 ms on HIGH.
- **Reset line between hits**: in ngspice it floats and drifts to about −5 V through the reset transistors' base–collector junctions.
  Rust treats it as undriven. Every diode on it is reverse-biased either way.
- **TRIG window**: the output during TRIG (0–2 ms) depends on where the free-running VCOs are when the hit lands, so it is not compared.
- **Zero crossings**: in the 10–30 ms window MID's output crosses zero at 147 Hz in Rust and 174 Hz in ngspice. The three VCA
  currents still agree within 2% there. The VCO1 + VCO3 mix hovers near 0 V, so crossing counts in that window do not measure pitch.

Reference numbers (TUNE 0.5, LEVEL 0.5, DECAY 0.5, accent 10 V, NOISE held at 7.5 V):

| | ngspice | Rust |
|---|---|---|
| VCO1 rest, LOW / MID / HIGH | 91.0 / 111.1 / 133.2 Hz | 91.1 / 111.3 / 133.4 Hz |
| VCO1 at 10 ms, LOW / MID / HIGH | 114.8 / 142.7 / 168.4 Hz | 115.1 / 143.2 / 168.9 Hz |
| LOW VCO1 at 40 / 150 ms | 104.4 / 96.3 Hz | 104.7 / 96.6 Hz |
| Output zero-crossing rate 100–200 ms, LOW / MID / HIGH | 96.8 / 120.1 / 141.1 Hz | 96.9 / 120.3 / 141.3 Hz |
| LOW rms 10–30 / 30–100 / 100–200 / 200–300 ms | 1.271 / 1.090 / 0.596 / 0.252 V | 1.299 / 1.107 / 0.605 / 0.257 V |
| MID rms 10–30 / 30–100 / 100–200 ms | 1.438 / 0.922 / 0.347 V | 1.461 / 0.940 / 0.349 V |
| HIGH rms 10–30 / 30–100 / 100–200 ms | 1.357 / 0.934 / 0.376 V | 1.381 / 0.947 / 0.382 V |
| LOW, DECAY 0, rms 100–200 / 200–300 ms | 0.292 / 0.063 V | 0.297 / 0.064 V |

Waveform correlation, Rust against ngspice over 0–100 ms: LOW 0.997, MID 0.996, HIGH 0.989.
The output peaks at about 2.7–2.9 V at LEVEL 0.5.
