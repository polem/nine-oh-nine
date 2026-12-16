# SD schematic reading — open points

Source: TR-909 service notes (Jun 15 1984), page 11, grid O–R / 2–11, and the SNARE DRUM text on p.6.
Parts list p.2: M5218L, TC4069UBP, 2SC2603, 2SA1115, 2SD1469-R, 1SS133; VR6 10k(B), VR7 500k(B), VR8 50k(B), VR9 10k(B) — all four knobs linear.

## Read
- **Trigger bus**: TRIG → R239 22k / R242 10k → Q39 → R246 22k → Q40 (PNP, R244 10k, R245 100 Ω to +15 V). Q40's collector is a bus to D56, D62, D63, R258, R267, R281, R292, R266 (~14.8 V during TRIG).
- **IC35 / ENV1**: TUNE wiper (R287 100k from +15 V, VR6, R284 10k: 1.25–2.5 V) → R249 100k → IC35a +, R248 470k → C66 0.01µ, kicked through D56 / R247 47k. IC35a and IC35b (R251/R252 100k, inverting) drive VDD/VSS of IC36 through R250/R253 1k with feedback taken after the 1k, so the rails are stiff. D57 RD18JB2 sits across VDD–VSS. ngspice gives ±1.875 V at rest, ±4.1 V at the end of TRIG and ±2.0 V 20 ms later — the p.6 figure (±2 V → ±5 V → 20 ms).
- **VCOs**: IC37a Schmitt (R262 100k to ground, R260 100k from its output, triangle via R269 100k on the − input; D62 / R275 10k from the bus) → R259 100k → three paralleled IC36 gates (pins 9/11/13 → 8/10/12) → R261 47k → IC37b integrator C69 0.01µ; Q44 (R258, R263 10k) across C69. VCO-2 is the same with IC38, R270–R274, R264 47k, C71 0.0068µ, Q45 (R267 1M, R268 10k).
- **Body**: each triangle → R283 10k (R305 10k) → antiparallel D65/D66 (D69/D70) → R288 1.5k / R289 47 (R304 2.2k / R303 47) → emitter of VCA Q50 (Q51). Q50 base: D68 → C83 0.1µ → R291 220k → C70 0.0047µ → R290 22k; Q51 base: D67 → C82 0.047µ → R295 220k → C79 0.01µ → R293 220k. Q46 (R281 100k / R282 22k) and Q49 (R292 100k / R296 22k) short the middle node during TRIG.
- **Snappy**: NOISE → R286 10k / R285 3.3k → C85 0.015µ / R302 220k → Sallen-Key low-pass IC40a (R301, R300 22k, C81 0.0033µ, C84 220p: 8.5 kHz, Q 1.9) → Sallen-Key high-pass IC39a (C76, C75 0.0022µ, R276 6.8k, R277 47k: 4 kHz, Q 1.3). Low-pass → C80 0.022µ → R299 4.7k / R298 47 → Q48 (2SD1469, base from ENV4 via R297 220k). High-pass → R278 22k / R279 47 → Q47 (2SD1469, base via R280 220k from D64 / C73 470p, ENV5); Q43 (R266 100k / R265 22k) shorts Q47's base during TRIG. Q47 and Q48 collectors → IC39b virtual ground, SNAPPY VR9 rheostat (C77 10p) as feedback.
- **Output**: IC39b → C78 0.47µ → R294 47k, plus Q50 and Q51 collectors, into IC40b virtual ground; LEVEL VR8 50k(B) rheostat as feedback.
- **ENV4**: D60 → C67 0.47µ (D59 to ground) discharged by TONE VR7 500k(B) + R254 100k, → R297 → Q48.

## Inferred, not read
- **Comparator polarity**: triangle on the − input and positive feedback on the + node is the only reading that oscillates (the inverters invert). The p.6 text says the pulse "turns its output to low"; through D62 into the + node it drives IC37a high, i.e. the inverters low. The phase-reset result is the same.
- **The trigger bus has no visible pull-down**, only the base dividers of Q46/Q49/Q43 (~41k together). Between hits a low comparator pulls its + node towards −6.75 V, so D62/D63 conduct and drag the bus to −2.5…−3.6 V. This lifts the lower threshold to −3.6 V (one comparator low) or −4.5 V (both), and Q44/Q45 conduct base–collector once the triangle swings below the bus. The two VCOs are therefore coupled: single periods alternate (VCO-1 179/203 Hz, VCO-2 260/288 Hz). Faithful to the reading (a tight crop along the bus shows no pull-down), but the rest pitches hinge on it. ngspice rest pitches by bus condition:

  | bus between hits | VCO-1 | VCO-2 | ratio |
  |---|---|---|---|
  | floating, as read (model) | 191.3 Hz | 266.7 Hz | 1.39 |
  | held at 0 V (D62/D63 still clamp the lower threshold to ≈ −1.1 V) | 224.7 Hz | 345.9 Hz | 1.54 |
  | pulled to −15 V (hidden resistor; symmetric ±6.75 V window, computed) | ≈ 147 Hz | ≈ 216 Hz | 1.47 = C69/C71 |

  Only the last case gives the C69/C71 ratio the p.6 text implies; a better scan or a measured unit should settle it. R258 (illegible) sets how hard Q44 loads VCO-1 in the floating case.
- **IC36 model**: with ±13.5 V into R259 100k the gate input is clamped one diode beyond a rail, so each gate group is a switch from R261 to VDD or VSS. Spice uses a level-1 CMOS pair, M=3, Kp·W/L 6.3e-4 A/V², Vto ±1.5 V (455 Ω per gate at Vgs 5 V, from the TC4069UB IOL spec), plus input protection diodes. Rust uses the same triode on-resistance, 1/(3K(Vgs−Vto)) ≈ 200 Ω, in series with R261. Pitch is then proportional to the rail: that is the "voltage-dependent resistor" of p.6, and the 20 ms pitch bend.
- **R248 470k** (boxed: a trimmer or a select-on-test part); the box text reads "4.70K" but only 470k gives the p.6 rail kick.
- **R258 100k**: value not legible; R267 reads 1M. Q44's 140 µA base current flows into IC37b's summing node during TRIG, so VCO-1 restarts from −0.7 V, VCO-2 from +0.6 V.
- **R260** (IC37a feedback) is labelled R280 in places; R280 is the 220k at Q47's base.
- **Non-E-series reads snapped**: C82 "0.049µ" → 0.047µ, C70 "0.0049µ" → 0.0047µ.
- **2SD1469-R reverse hFE 150** (Q47, Q48): muting-transistor class value borrowed from the 2SC2878 datasheet; it sets the snappy gain. Q50/Q51 are unlabelled and use the BD's 2SC2603 model (Br 6).
- **TONE direction**: position 1 = most resistance = longest ENV4 decay (47–280 ms).
- **R294 47k** carries the "NOISE" waveform annotation, not a connector: IC39b's output reaches IC40b through it.

## Stubbed (not yet traced)
- **ENV2 / ENV3** (D67, D68 anodes): from the accent gate around Q4 (p.6: "ENV 3 … controlled by an ACCENT coming through Q4 currently gated by the TRIG"), off this block. Stubbed as `accent_volts` during TRIG, as the BD's `vacc`.
- **ENV4 source**: Q42 is an emitter follower from IC34a (accent ×3.13, R240 4.7k / R241 10k) through D60, but its base network (C68 0.0068µ, R256 1M, D61, IC34b) is not resolvable. Stubbed as `accent_volts` − Vbe during TRIG. R254's lower end is taken as ground.
- **ENV5 source** (Q41 gate, IC34b with R243 10k / R255 100k, D58, R257 100k): not resolvable. Since Q43 mutes Q47 during TRIG, ENV5 must outlast TRIG; stubbed as `accent_volts` decaying after TRIG with C68 · R256 = 6.8 ms, the only readable RC in that cluster. This sets the snappy high-pass burst and is the least certain part of the voice.
- **Accent level** is a stub: one `accent_volts` (default 10 V) feeds ENV2–ENV5.
- **NOISE**: shared 4006 LFSR (`noise.rs`). Deterministic references use a constant 7.5 V (noise off); `trrandom` uniform 0–15 V at 2.2 µs is the commented alternative. The R286 input's route to the NOISE net is inferred.

## Rust vs ngspice (noise off, all knobs 0.5, accent 10 V)
| | ngspice | Rust |
|---|---|---|
| IC36 rail end of TRIG / +10 ms | 4.095 / 2.439 V | 4.089 / 2.433 V |
| VCO-1 / VCO-2 first cycle after TRIG | 383.6 / 476.2 Hz | 390.1 / 491.0 Hz |
| VCO-1 / VCO-2 mean, 100–300 ms | 191.3 / 266.7 Hz | 193.4 / 271.5 Hz |
| out RMS 2–5 / 5–10 / 10–30 / 30–100 ms | 1.975 / 2.295 / 1.307 / 0.369 V | 2.005 / 2.337 / 1.296 / 0.378 V |
| out peak | 3.303 V | 3.302 V |

With noise (ngspice uniform source at the LFSR's 7.5 V deviation vs `NoiseGenerator`), out RMS 30–100 / 100–200 ms:
SNAPPY 1: ngspice 0.548 / 0.208 V, Rust 0.554 / 0.205 V; SNAPPY 0: ngspice 0.363 / 0.023 V, Rust 0.372 / 0.022 V.

The model runs 1–3% sharp: ngspice's comparators slew at 1 V/µs, the model switches at once (as in the BD).
