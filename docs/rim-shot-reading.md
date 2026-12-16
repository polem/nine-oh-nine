# Rim shot schematic reading

Source: TR-909 service notes (Jun 15 1984), page 11, grid H–J / 5–10, read on the 400 dpi scan. The scan is legible everywhere in this block. Neither p.6 nor p.7 describes the rim shot circuit. Page 9 has Roland's oscillogram of the output for R417 = 3.3K and 12K (2 ms/div, MULTI OUT, knobs centred).

**Board revision: late** (SN 415300 and up, p.7): R417 3.3k instead of 12k ("more realistic sound"), and R392/R393 1M with R495 1k on the TRIG OUT driver.

Second reading: Lemus ro-drums-909-v0.2.14 `rs.cir`. It was used only to cross-check connections and values; every adopted fact was checked against the scan.

## Now read
- **Front end:** TRIG → C111 0.018µ → node X. From X, R399 22k goes to Q63's base (R398 10k to ground). D89 (anode at X) feeds the R396/R395 22k divider, whose midpoint drives the + inputs of all three resonators.
- **Accent buffer IC48b:** ACC (the accent DAC shared with the hand clap: the ACC line runs on to IC26a's + input) → + input; R397 4.7k to ground and R406 10k feedback, gain 1 + R406/R397 = 3.13. The output feeds Q64's emitter and R402 1M to its base.
- **Accent gate:** Q63's collector pulls Q64's base through D90 (anode towards R400) and R400 47k. Q64 charges ENV (C119 0.047µ) through R401 2.7k.
- **Resonators:** non-inverting op-amps, each with a bridged-T in its feedback: two capacitors in series, a 2.2k shunt to ground (ground symbol legible on all three), and a bridge resistor.
  - F1 = IC48a: C113 and C112 0.01µ, R394 2.2k, R407 470k.
  - F2 = IC49a: C116 and C115 0.027µ, R411 2.2k, R414 330k.
  - F3 = IC49b: C118 and C117 0.0047µ, R404 2.2k, R416 470k.
- **Mix:** R408 12k (F1), R415 12k (F2) and R417 3.3k (F3) join at one node, clipped by D91/D92 antiparallel to ground. R423 12k then goes to the R418 680 Ω node.
- **VCA Q65 (S):** collector on the R418 node, emitter on IC50a's virtual ground (the emitter arrow is on the IC50a side), base from ENV through R403 1M.
- **IC50a:** LEVEL VR19 100k(B) with C120 220p as feedback.
- **IC50b:** Sallen-Key high-pass C121, C122 0.01µ, R420 220k, R422 22k from the C121/C122 junction to the inverting input, gain 1 + R421/R419 = 2. The drawing takes the voice output at IC50b's output.

## Decided against the drawing
- **The output is taken at IC50a, not IC50b.** The drawing routes IC50b's output to the connector, and its Sallen-Key high-pass (f0 ≈ 230 Hz, Q ≈ 1.6) would reshape F2's 220 Hz line and cut the slow lobes. Two independent sources disagree with it:
  - Roland's own p.9 oscillogram (R417 = 3.3K) shows flat-topped clipped cycles in both polarities, then a deep slow negative lobe near 5 ms. IC50a's output in ngspice has both; IC50b's has tilted tops and a large positive spike near 5.5 ms that the oscillogram lacks.
  - Lemus ro-drums-909-v0.2.14 keeps IC50b as drawn by default in `rs.cir`, but its calibration table (`model.md`) takes the output at IC50a, and `rs.cir` notes that the unit it plays has IC50a's output at the jack (and that C121/C122 at 0.047µ would fit every recording better). The brief for this work reports five units agreeing on IC50a; the Lemus files read here do not give that count.

  IC50b stays in the netlist as IC50a's load (`o50b`, for comparison); the Rust model leaves it out.

## Stubbed
None: the `vacc` accent stub is replaced by the IC48b buffer from the shared DAC.

## Inferred, not read
- **Q65 is a saturated voltage-controlled resistor**, the same form as BD's Q12 and Q6.
- **The accent DAC is an ideal 5 V·code/63 source behind 2.54 kΩ.** IC48b's + input draws no current, so the buffer sees the open-circuit voltage.
- **The latch IC10's output resistance (about 600 Ω) is left out** of TRIG. It adds about 10 µs to C111's 0.4 ms differentiation.
- **The op-amps are modelled as M5218s** (rail clamp ±13.5 V).

## Left out
- **The TRIG OUT driver** (Q66, Q67, R392, R393, R409, R410, R495, R412, R413, C114) drives the DIN jack, not the audio path. On late boards R392 and R393 are 1M, so its load on TRIG is negligible.
- **C109 and C110** are supply decoupling.
- **The multi-jack board's load** (R515 1k, C506): MULTI OUT is measured with a plug in, which opens the normal contact.

## Lemus cross-check (ro-drums-909-v0.2.14 `rs.cir`)

| Item | Scan | Lemus | Model |
|---|---|---|---|
| Accent buffer IC48b, gain 1 + R406/R397 | read | same | adopted |
| D89, D90 orientation | read | same | same |
| Q63 / Q64 / C119 / R401 / R403 | read | same | same |
| Resonator values, shunts to ground | read | same | same |
| R417 3.3k (late) | read, with the p.7 change | default 3.3k | 3.3k |
| Q65 emitter on IC50a's virtual ground | read (arrow) | same | adopted (the previous model had it reversed) |
| Output tap | IC50b drawn | IC50b by default; IC50a in its calibration (the unit it plays) | IC50a, from p.9 and the units |
| C121/C122 | 0.01µ | 0.01µ printed, 0.047µ fits recordings better | not used (IC50b left out) |
| Latch output resistance | — | 600 Ω | left out |
| Multi-jack board load | p.12 | modelled | left out (plugged MULTI OUT) |

## Rust model versus ngspice
- **Q63 is a switch.** It stays on while its unloaded base divider exceeds the Vbe at which it can still sink Q64's base current: (accent − ENV)/(R401·β) + VBE/R402. While it is on, Q64 is saturated.
- **C111 and C119 are integrated with 8 substeps per sample**, because their time constants are about 0.1 ms.
- **Each resonator switches between two linear state-space models.** In linear mode the inverting input follows the drive. In saturated mode the output is held at the ±13.5 V rail.
- **The D91/D92 node uses the previous sample's Q65 collector voltage** for the R423 return current.
- **ENV rests at 0.18 V in ngspice, from Q64 leakage; in the model it rests at 0 V.**

| LEVEL 0.5 | ngspice | Rust |
|---|---|---|
| IC48b output, code 10 / 47 | 2.48 / 11.67 V | same (formula) |
| ENV (C119) peak, code 10 / 47 | 2.33 / 11.11 V | — |
| resonances (40 ms DFT), code 10 | 218 / 492 / 1048 Hz | 218 / 489 / 1046 Hz |
| RMS 0–2 / 2–10 / 10–20 / 20–40 ms, code 10 | 0.504 / 0.403 / 0.167 / 0.0316 V | 0.491 / 0.403 / 0.152 / 0.0325 V |
| RMS 0–40 ms, code 47 | 0.699 V | 0.687 V |
| Vp-p, code 10: IC50a / IC50b (drawn) | 1.16 / 3.75 V | 1.14 V (IC50a) |

- **The model is 9 % low in 10–20 ms at code 10** (7 % at code 47). ENV rests at 0.18 V in ngspice and 0 V in the model; with the real accent ENV now peaks at 2.3 V instead of the old 10 V stub, so that offset weighs on Q65's closing. Not verified further.
