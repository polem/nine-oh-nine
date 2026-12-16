# Hand clap schematic reading

Source: TR-909 service notes (Jun 15 1984), page 11, grid H–J / 11–16, read on the 400 dpi scan. Every value in the block is legible. Neither p.6 nor the p.7 change table mentions the hand clap or TM. Page 9 has Roland's oscillogram of the clap (500 mV/div, 10 ms/div, MULTI OUT, knobs centred): four bursts at roughly even spacing, the fourth opening the long tail.

Second reading: Lemus ro-drums-909-v0.2.14 `hc.cir`. It was used only to cross-check connections and values; every adopted fact was checked against the scan.

## Now read
- **Accent buffer IC26a:** ACC (the accent DAC shared with the rim shot) → + input. R206 4.7k to ground, R212 10k feedback, and R496 100k from the − input to −15 V (an arrow stub; the "SN UP to 371499 SURFACE MOUNTED" note points at R496, so it is on every unit, mounted on the foil side early on). Output = ACC·(1 + R212/R206 + R212/R496) + 15·R212/R496 = 3.23·ACC + 1.5 V, clipped at the rail from DAC code 47 up.
- **Trigger gate:** TRIG → R215 22k (R216 10k to ground) → Q35. Q35's collector pulls Q36's base through R210 22k; R211 10k from base to emitter. Q36 (PNP) has its emitter on IC26a's output. Its collector feeds R213 22k → node n4 (R218 22k to −15 V) and, by the long trace down the left edge, D52's anode.
- **IC29 AN6912** (LM339 pinout: pin 3 to ground, pin 12 to −15 V; open-collector outputs):
  - Ladder R219, R217, R214 4.7k from ground to −15 V: −5 V (m5) and −10 V (m10).
  - **a** (4 −, 5 +, out 2): − on n4, + on m10. Output to R229 1M and C62 0.027µ, both to ground (the dashed box only groups them).
  - **b** (8 −, 9 +, out 14): − on m5, + on C62. Output to R227 2.7k → p (R228 5.6k to ground) and to C64 0.001.
  - **c** (6 −, 7 +, out 1): − on b's output, + on m5. Output to R220 82k (to ground) and D54's anode; D54's cathode is ENV1 (C65 0.47µ/50 to ground).
  - **d** (10 −, 11 +, out 13): − on p, + on dp (R225 1M from ENV1). C63 220p from the output to dp.
  - d's output, C63, R222 10k (to ground), R226 68k and R221 18k meet at Q40's base; R221's other end is d's output too (see the decision below).
  - C64's other end: R226, and D55 (anode on the −15 V arrow).
  - Q40: emitter on −15 V, collector through R223 330 Ω to ENV1. R224 470k leaves from the collector node to Q38's left base (R238 15k to ground).
- **Q38** (dual PNP in a dashed outline, no type printed: "All PNP 2SA1115-F" applies): emitters through R235 15k from IC26a's output. Left collector → IC30 (BA662A) pin 1. Right collector to −15 V. Right base: R230 2.2k to ground and R494 47k to TM 10k(B), whose ends go to ground and −15 V.
- **IC30 BA662A:** − (pin 2) from IC26b through C56 0.022µ / R202 39k, R201 1k to ground; + (pin 3) R236 1k to ground. Pins 4 and 7 to ground, pin 9 to the +15 V arrow, pin 5 to −15 V, pin 8 NC. Output pin 6: R237 82k to ground and C58 0.001 to IC28a's − input.
- **Band-pass IC26b:** multiple feedback. NOISE → R208 47k → node with R209 10k to ground; C42 4.7n to the − input, C43 4.7n to the output, R207 150k output to − input. 963 Hz, Q 2.1, gain −1.6.
- **Reverb path:** IC26b → C55 0.47µ/50 → R204 1k → C57 0.47µ/50 to ground → R205 3.3k → Q37's collector (R203 47 Ω to ground). **Q37 (S)'s emitter is on IC28a's virtual ground** (the arrow is on that side; the previous model had it reversed). Base: D52 → C59 0.1µ → R233 470k → C61 0.1µ (D53 to ground; also surface-mounted up to SN 371499) → R234 470k.
- **Output IC28a:** LEVEL VR20 50k(B) as its feedback.
- **ADJUSTMENT** (the boxed note in the block): "LEVEL: Center, MULTI OUT, TM", a drawn clap envelope of four teeth, "2Vp-p".

## Decided against the drawing: R221 in series with Q40's base
The drawing joins d's output (pin 13) straight to the Q40 base line, so R221 18k is shorted. Both readings were run in ngspice (code 10, `r221=1m` for the drawing); both reset ENV1 four times in the window, so the count does not decide. What does:
- **Gap pattern.** As drawn, d's output only swings from −15 V to Q40's base clamp (−14.35 V), so C63's kick is 0.65 V and Q40 stays on 84 µs: ENV1 is reset only to −12.1 V after the first tooth, and the resets come at 0, 12.2, 19.0, 25.9 ms, one long gap then short ones (1.8:1, whatever C65 is). With R221 in series, d's output swings to −5 V, C63 holds Q40 on 300 µs, ENV1 is reset to −14.2 V each time and the in-window gaps are equal (12.97, 12.62 ms). Only that can give the even ~10.7 ms spacing of the p.9 oscillogram and Lemus's units.
- **Burst length.** As drawn, I_ABC's half-width after each later reset is 0.09 ms (ENV1/32 ends 66 mV further from TM's side, about 12× less current): clicks. In series it is about 0.5 ms, with a few ms of decay, as the p.9 bursts.
- **Tail.** As drawn, d is sinking at the window's end and holds Q40's base at −15 V, so C64/R226 cannot fire it. In series C64 fires the last tooth at the window's end, and ENV1's slow recovery from it opens the tail, as on p.9 and in the drawn ADJUSTMENT envelope.

The model uses R221 in series: the TR-808's topology, and Lemus's reading of a clone board. The reset transistor is labelled Q40 on this page; later boards call it Q86 (Lemus).

## The generator as modelled
- TRIG lifts n4 above −10 V, a sinks and empties C62; when TRIG ends C62 recharges through R229 1M, and b sinks while C62 is below −5 V: a window of 2 ms + 27 ms·ln 3 = 31.7 ms.
- In the window b pulls p to −10.1 V and c lets R220/D54 charge ENV1 towards ground (τ = 38.5 ms). Each time ENV1 passes p, d releases, Q40 slams ENV1 down through R223 to −14.2 V, and C63 holds it 300 µs.
- At the window's end b releases: C64 kicks Q40 once more, and c stops the charging, so ENV1 recovers only through R223/R224/R238 (τ ≈ 230 ms).
- Q38 compares ENV1/32 (R224/R238) with TM's −0.50 V: I_ABC peaks while Q40 is on (90 µA at code 21), then falls by e for every 26 mV ENV1/32 rises.
- **Teeth (ngspice, code 10): 0, 12.97, 25.59, 31.69 ms**, gaps 13.0 / 12.6 / 6.1 ms. The window (31.7 ms) is right, but the printed C65 makes the period too long, so the last tooth comes only 6.1 ms after the third. The p.9 oscillogram and Lemus's units (0.5/10.8/22.6/32.4 ms) are evenly spaced at about 10.7 ms; that needs C65 about 0.39µ (−17 %, within an electrolytic's tolerance; Lemus fits −17 %). The model now uses 0.39µ: two independent sources (Roland's own oscillogram and measured units) outweigh one printed electrolytic value. ngspice then gives teeth at 0, 11.25, 22.0, 31.75 ms (gaps 11.3 / 10.8 / 9.8 ms).

## TM
The ADJUSTMENT was done on `spice/hand_clap.cir`: LEVEL 0.5, accent code 21, NOISE as `trrandom(1 3.333u 0 13 7.5)` (`nrand=1`), peak-to-peak of IC28a's output over 400 ms from the hit, three seeds (`.options seed=1..3`), no jack-board load (a plug in MULTI OUT opens the normal contact). The note gives no accent, but on sequenced steps the firmware gives the clap codes 21 to 47 only (21 on a plain step, see firmware-reading.md), so a technician running a pattern sees code 21. An earlier trim at code 10 gave TM = 0.275, which plays a plain step at 3.9 Vp-p.

| TM | Vp-p at code 21, seeds 1 / 2 / 3 | mean |
|---|---|---|
| 0.22 | 1.42 / 1.11 / 2.18 | 1.57 V |
| 0.230 | 1.73 / 1.36 / 2.66 | 1.92 V |
| **0.232** | 1.80 / 1.41 / 2.76 | **1.99 V** |
| 0.235 | 1.90 / 1.49 / 2.97 | 2.12 V |
| 0.24 | 2.08 / 1.64 / 3.25 | 2.32 V |
| 0.275 | 3.55 / 2.86 / 5.41 | 3.94 V |

**TM = 0.232** of its travel from the −15 V end is the default (`.param tm`, `TM` in Rust). Lemus reads the same note as 0.255 on its netlist and fits 0.30 to a recorded unit; this trim moves further from that fit. A noise realisation moves Vp-p by ±20 %, so the setting is good to about ±0.01. At 0.232, TM's wiper sits at −11.5 V and Q38's right base at −0.50 V.

TM sets only the OTA path; the reverb path (Q37) does not see it. Lowering it from 0.275 to 0.232 drops the teeth by 6 dB and so lifts the tail against them (ngspice, code 21, 2–4 kHz, 3 seeds, 10 ms windows against the loudest 2 ms of the teeth): −19.1 / −28.3 / −31.3 / −35.1 / −44.9 dB at 50 / 75 / 100 / 150 / 300 ms before, −19.2 / −23.6 / −25.5 / −29.0 / −38.8 dB after.

## The tail against a recording (no schematic cause found)
A fit to a recording of a real unit put its 2–4 kHz tail at −6 to −12 dB against the teeth at 100–150 ms and −19 dB at 300 ms, and its spectrum +14 dB at 500 Hz. The recording's common tail, measured on kick clicks, is 11 dB above the model at 75 ms. Checked against the scan:
- **Which path carries the tail** (ngspice, code 21, each path cut in turn with R234 = 1G or C58 = 1f): past 60 ms the tail is all Q37's. The OTA path falls about 0.6 dB/ms after the fourth tooth: I_ABC drops by e per 0.84 V of ENV1, which recovers through R223/R224/R238 with τ = 0.39µ·485k = 190 ms. It is 50 dB down at 100 ms.
- **The reverb path's spectrum comes from printed values:** IC26b's band-pass (962 Hz, Q 2.1), then R204 1k with C57 0.47µ, a low-pass near 440 Hz, ahead of R205/R203 (3.3k/47). Its 2–4 kHz content is therefore 15–20 dB below its 500 Hz content. C55, C57, R204, R205 and R203 are all legible, and Lemus reads the same.
- **The reverb envelope:** D52 charges C59 to IC26a's output (6.5 V at code 21, 3.7 V at code 10). R233·C59 and R234·C61 are 47 ms each, and only Q37's base discharges them. All values are legible and nothing is missing.
- **Code 21 against code 10:** the higher code charges C59 harder and raises I_ABC. At equal TM, the 2–4 kHz tail rises only 1–1.5 dB against the teeth. The code matters through the TM trim (above).
- **After the trim** (Rust, code 21, 2–4 kHz): −23.9 / −27.5 / −37.4 dB at 100 / 150 / 300 ms. Adding the recording's 11 dB common excess gives about −13 / −16.5 / −26 dB. That leaves 1–10 dB at 100–150 ms and about 7 dB at 300 ms that no schematic element explains (before the trim, 7–17 dB and 14 dB). The 11 dB was measured only at 75 ms; it is not known at 150–300 ms.
- **p.9, the second source,** read in pixels. The time scale comes from the teeth (3.5 px/ms); the 10-division baseline would give 4.2 px/ms, and teeth 8.8 ms apart. The broadband envelope against the teeth is about −9 dB at 50 ms, −12 at 63, −16 at 74 and −26 at 90. From 105 ms it is below the trace's width, about −35 dB. Against ngspice at TM 0.232 (−18.8 / −15.8 / −17.7 / −20.8 / −22.4 dB at 50 / 63 / 75 / 90 / 100 ms):
  - p.9 is about 10 dB louder at 50 ms and 4 dB louder at 63 ms. After the fourth tooth it decays at about 0.33 dB/ms, against the model's 0.6.
  - From 90 ms on it is about 5 dB below the model.
  - The strokes between the fourth tooth and 85 ms are 2.3–3.5 ms apart (about 300–430 Hz). That is the reverb path's band, not the OTA's 960 Hz.
  - So p.9 agrees with the recording that the early tail (40–75 ms) is too weak, and disagrees with it from 100 ms on. The model sits between the two.

The open items are inferred elements, not printed ones: Q37's conduction (the (S) part, BR 6, fitted by Lemus), which sets the reverb path's level and how fast it closes, and the BA662A's gain law against I_ABC. Neither is changed on this evidence.

## Stubbed
None. The nearest to a stub is the BA662A's I_ABC pin held at a fixed 1.2 V above −15 V (below).

## Inferred, not read
- **BA662A as a bipolar OTA:** I_out = I_ABC·tanh((V+ − V−)/2VT), its I_ABC input (pin 1) held 1.2 V above −15 V (as a CA3080's). The R202/R201 1/40 attenuator in front of it fits that reading.
- **AN6912 comparators** as ideal open collectors, 100 Ω to −15 V when sinking (ngspice `SW`, the Rust model the same conductance), switching on their inputs' sign with no offset.
- **Rest state:** outside the window p = 0 V and ENV1 relaxes towards 0 V, so d sits on its threshold. In ngspice D54's reverse leakage holds ENV1 at −1.2 mV and d stays sinking; the Rust model starts ENV1 at −1 mV. On a real board the AN6912's input offset and bias currents decide it.
- **Q38 as two matched 2SA1115s** (the page's default PNP; no type is printed at Q38). The parts list (p.2) has one dual PNP, the 2SA798-G, also labelled on the hi-hat, so Q38 is probably one; Lemus uses it. Only the base currents and the Early effect differ.
- **Op-amps as M5218s** (rail clamp ±13.5 V).
- **The accent DAC** is an ideal 5 V·code/63 source behind 2.54 kΩ; IC26a's + input draws no current.
- **The multi-jack board's load is left out:** the adjustment is made with a plug in MULTI OUT, which opens the normal contact.

## Lemus cross-check (ro-drums-909-v0.2.14 `hc.cir`)

| Item | Scan | Lemus | Model |
|---|---|---|---|
| IC26a gain and R496 to −15 V (+1.5 V) | read | same | adopted |
| Q35/Q36 gate, D52 from Q36's collector | read | same | adopted (replaces the `vacc` stub) |
| R213/R218 22k divider to comparator a | read (old notes had R213/R214) | same | adopted |
| Ladder R219/R217/R214 4.7k | read (old notes had R218 in it) | same | adopted |
| Comparator pins and polarities a–d | read | same | adopted |
| R221 | shorted by a wire | in series (808, clone board) | in series, from p.9 |
| D55 anode on −15 V | read | same | adopted |
| R224 from Q40's collector, not ENV1 | read | same | adopted |
| R235 from IC26a's output | read | same | adopted: accent scales I_ABC |
| Q38 type | none printed (2SA1115 default; 2SA798-G the parts list's only dual) | 2SA798 | 2SA1115 |
| Q37 emitter on the virtual ground | read (arrow) | same | adopted |
| Q37 reverse beta | — | BR 6.5, fitted | BR 6 |
| BA662A I_ABC pin | pin 1 | `ota rs=450` model | tanh OTA, no input resistance |
| C65, C57 | 0.47µ printed | −17 %, −19 % fitted to units | C65 0.39µ (p.9), C57 printed |
| TM | ADJUSTMENT note | 0.255 from the note, 0.30 fitted to a unit | 0.232, the note done on this netlist at code 21 |
| Latch output resistance, jack board | — | 600 Ω, modelled | left out |

## Rust model versus ngspice
- **The generator runs at 8 substeps per sample** (2.6 µs at 48 kHz). Comparators switch on the previous substep's inputs; C62 is updated exactly, the other capacitors by forward Euler.
- **Q40 is a fixed-VBE switch**: off until its base Thevenin passes −15 V + 0.65 V, then its base is clamped there and its collector takes min(β·I_B, what R223 can pass), saturating at 50 mV.
- **D55 is an ideal 0.6 V clamp**; D54 uses the exponential diode in series with R220. D54's reverse leakage is left out.
- **Q38's two bases are solved with their base currents** through the R224/R238 and R494/R230 Thevenins, with the Early effect on the collectors, once per sample from the substeps' mean Q40 collector voltage.
- **Q36 is a switch:** on during TRIG if R210 can pull its base current past R211's (false below DAC code 3); D52 then charges C59 from IC26a's output minus 50 mV, as before.
- **Q37's load on C57 is ignored**, as BD does for Q12/Q6.

| test sine 960 Hz, LEVEL 0.5 | ngspice | Rust |
|---|---|---|
| ENV1 resets / output onsets (code 10) | 0, 12.97, 25.59, 31.69 ms / frames 0, 13.0, 25.5, 31.75 | frames 0, 13.0, 25.5, 31.5 |
| RMS 0–40 ms, code 10 / 21 / 47 | 0.0710 / 0.1300 / 0.2701 V | 0.0716 / 0.1316 / 0.2754 V |
| RMS 40–80 / 80–150 / 150–300 ms, code 10 | 0.0432 / 0.0281 / 0.0131 V | 0.0442 / 0.0286 / 0.0134 V |
| I_ABC peak, code 10 / 21 / 47 | 54 / 90 / 169 µA | — |
| C59 peak, code 10 / 21 / 47 | 3.65 / 6.47 / 12.92 V | — |
| Vp-p with noise, code 21 | 1.99 V (trrandom, 3 seeds: 1.41–2.76) | 1.67 / 1.74 / 1.61 V (LFSR after 0.2 / 0.3 / 0.45 s of pre-roll) |
