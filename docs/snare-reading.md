# SD schematic reading

Board: voicing board VG 73133090, PCB 2291084903 3/3, the **late board**. Its page-10 address map notes that early PCBs had two parts numbered Q40, one renamed Q86 on later PCBs; this board has a single Q40, the trigger-line driver below.
Sources: TR-909 service notes (Jun 15 1984), p.11 (400 dpi scan, grid O–R / 2–11), the SNARE DRUM and SNAPPY text on p.6, the SD oscillograms on p.9. The older low-resolution scan is superseded.
Parts list p.2: M5218L, TC4069UBP, 2SC2603, 2SA1115, 2SD1469-R, 1SS133; VR6 10k(B), VR7 500k(B), VR8 50k(B), VR9 10k(B).

## Read
- **Trigger line**: TRIG → R239 22k / R242 10k → Q39 → R246 22k → Q40 (PNP, R244 10k, R245 100 Ω to +15 V). Q40's collector drives a line to D56, D62, D63, R258, R267, R281, R292, R266 (~14.8 V during TRIG). The 400 dpi scan shows no other part on it: **between hits it floats**, loaded only by the Q46/Q49/Q43 base dividers (see "Q40 line" below).
- **Accent**: the DAC (RM0621, off the page) drives IC34b + (non-inverting, R240 4.7k to ground, R241 10k feedback: ×3.13), labelled ACC. IC34a inverts ACC ×0.1 (R255 100k in, R243 10k feedback) and is the return of R254. Q41 and Q42 are 2SA1115 PNPs with their emitters on ACC.
  - **Q41** (the p.6 text's "Q4"): base through R257 100k and D58 to Q39's collector, collector onto the gated accent line feeding D67 (ENV2), D68 (ENV3) and D64 (ENV5). It conducts while Q39 does, i.e. during TRIG.
  - **Q42**: collector through D60 onto C67 (ENV4); base through R256 1M to a node that C68 0.0068µ ties to ACC and D61 ties to Q39's collector. TRIG pulls that node down and Q42 charges C67; after TRIG, R256's current charges C68 and runs Q42 out over ~10 ms.
- **IC35 / ENV1**: TUNE wiper (R287 100k from +15 V, VR6, R284 10k: 1.25–2.5 V) → R249 100k → IC35a +, R248 470k (a plain resistor on the new scan) → C66 0.01µ, kicked through D56 / R247 47k. IC35a and IC35b (R251/R252 100k, inverting) drive VDD/VSS of IC36 through R250/R253 1k with feedback taken after the 1k. D57 RD18JB2 across VDD–VSS. ngspice: ±1.875 V at rest, ±4.1 V at the end of TRIG, ±2.4 V 10 ms later (p.6 figure: ±2 V → ±5 V → 20 ms).
- **VCOs**: IC37a comparator (R262 100k to ground, R260 100k positive feedback from its output, triangle via R269 100k on −; D62 / R275 10k from the trigger line on +) → R259 100k → three paralleled IC36 gates (9/11/13 → 8/10/12) → R261 47k → IC37b integrator C69 0.01µ (modelled +3 %, see below); Q44 (base R258 from the line, collector R263 10k) across C69. VCO-2 is the same with IC38, R270–R274, R264 47k, C71 0.0068µ, Q45 (R267 1M, R268 10k).
- **Body**: each triangle → R283 10k (R305 10k) → antiparallel D65/D66 (D69/D70) → R288 1.5k / R289 47 (R304 2.2k / R303 47) → **collector** of VCA Q50 (Q51), whose **emitter** goes to IC40b's summing node (the arrow is on the summing-node lead). Q50 base: D68 → C83 0.1µ → R291 220k → C70 0.0047µ → R290 22k; Q51 base: D67 → C82 0.047µ → R295 220k → C79 0.01µ → R293 220k. Q46 (R281 100k / R282 22k) and Q49 (R292 100k / R296 22k) short the middle node during TRIG.
- **Snappy**: NOISE (a line from the right edge of the block) → R286 10k / R285 3.3k → C85 0.015µ / R302 220k → Sallen-Key low-pass IC40a (R301, R300 22k, C81 0.0033µ, C84 220p) → Sallen-Key high-pass IC39a (C76, C75 0.0022µ, R276 6.8k, R277 47k). Low-pass → C80 0.022µ → R299 4.7k / R298 47 → collector of Q48 (2SD1469; base from ENV4 via R297 220k). High-pass → **R278 2.2k** / R279 47 → collector of Q47 (2SD1469; base via R280 220k from C73 470p, which D64 charges from the gated accent line: ENV5). Q43 (R266 100k / R265 22k) holds Q47's base down during TRIG. Q47/Q48 emitters → IC39b virtual ground, SNAPPY VR9 rheostat (C77 10p) as feedback.
- **ENV4 discharge**: C67 0.47µ/50 BP (D59 to ground) through TONE VR7 500k(B) + R254 100k into IC34a's −0.1 × ACC.
- **Output**: IC39b → C78 0.47µ → R294 47k, plus Q50 and Q51 emitters, into IC40b virtual ground; LEVEL VR8 50k(B) rheostat as feedback.

## The Q40 line between hits: floating
The primary evidence is the 400 dpi scan: the line has no part to −15 V or to ground. The old scan's blur left room for a hidden pull-down. The VCOs' behaviour agrees with the scan (ngspice, rest ratio, all knobs 0.5 unless stated):

| line between hits | C69 0.01µ (printed) | +2 % | +3 % (adopted) | +6 % |
|---|---|---|---|---|
| floating (adopted) | 1.447 (185.6 / 268.6 Hz) | 1.500 | 1.499 (180.6 / 270.6 Hz) | 1.500 |
| 100k to −15 V (test) | 1.463 (157.6 / 230.6 Hz) | — | 1.500 | 1.552 |

With the floating line, each low comparator pulls the line below ground through D62/D63, and that shifts the other VCO's lower threshold. The VCOs are therefore coupled and lock at 3:2 across a band of C69 values. A pull-down narrows that band: at C69 +6 % the ratio drifts to 1.552.

## C69 +3 %: a tolerance offset, adopted

What the evidence supports is "at or above 3:2", not "locked at 3:2": Lemus's unit measures 1.499–1.525 and the recording 1.52–1.57, while the model holds 1.498–1.501 at every TUNE. Rust at +4.5–6 % (1.51–1.55) would fit those figures as well; that spread is left open.
Re-reading the 400 dpi scan around Q40, D62/D63, both comparators, Q44/Q45 and the IC36 gates finds no misread value or missing part: the line is the VCOs' only coupling, and C69/C71 are the only parts that differ between them. The printed values give a free ratio of 0.01/0.0068 = 1.471. That is 3:2 rounded to E6 values (3:2 needs C69 = 1.5 × 0.0068µ = 0.0102µ, +2 %). The model as printed sits just below the lock band, at 1.447 with single periods alternating (VCO-1 175/194 Hz).

Every independent measurement sits at or above 3:2:
- Lemus's AudioRealism unit: 1.499–1.525. With the printed values, its model's VCO-1 runs 3.4–4.0 % sharp against that unit while VCO-2 is within 1.4 %, so the offset is on VCO-1's side (C69), not C71's.
- A fit to a recording of a real TR-909 (Jeff Mills, 909 alone, TUNE ≈ 0.71): 1.52–1.57 over a window that includes the bend.

Symmetric changes do not reach the lock (ngspice, TUNE 0.71, rest ratio): ±14 V comparators 1.453, Q44/Q45 reverse beta 1 or 20 1.462/1.435, R258 = R267 = 10M 1.462. Only an asymmetry does: C69, C71, or R258 alone. R258 alone at 10M locks at 1.504, but R258 = R267 by symmetry stays the best reading of an unprinted value.

C69 +3 % sits inside the lock band of both models (ngspice locks from +2 % to beyond +6 %, Rust from +1.5 % to +4.0 % at 44.1/48/96 kHz, TUNE 0–1 and codes 10/21/47; above that Rust drifts to 1.51–1.55 while ngspice stays locked, so the real lock width is unknown; at +9 % ngspice jumps to 1.60). Rest ratio with C69 +3 %, ngspice / Rust:

| TUNE | 0 | 0.5 | 0.71 | 1 | 0.71, code 47 |
|---|---|---|---|---|---|
| ngspice | 1.498 | 1.499 | 1.500 | 1.501 | 1.500 |
| Rust | 1.500 | 1.499 | 1.500 | 1.501 | 1.500 |

The lock pulls VCO-1 down (TUNE 0.71: 211.0 → 205.2 Hz, ngspice) and raises the bend ratio (1.466 → 1.509 over 2–20 ms). TUNE absorbs the absolute pitch, so the recording's higher partial 1 is no evidence either way. The same holds for p.9 (low confidence): it hints at a higher rest pitch and a faster decay, not at the ratio, and the offset moves VCO-1 about 3 % the other way.

## Inferred, not read
- **R258 1M**: its value is printed on neither scan. It is taken equal to R267 (1M, read), which does the same job for VCO-2. The old reading's 100k gave 191 / 267 Hz.
- **Comparator polarity**: triangle on the − input and positive feedback on the + node is the only reading that oscillates. The phase reset through D62 is unaffected either way.
- **IC36 model**: each gate group switches R261 between VDD and VSS through the level-1 MOSFETs' triode resistance (455 Ω per gate at Vgs 5 V, TC4069UB IOL spec). Pitch follows the rail, which is the "voltage-dependent resistor" and the 20 ms bend of p.6.
- **Transistor models**: the reverse betas set the VCA gains, and no datasheet states them. Q50/Q51 (2SC2603) use BR 6. Q47/Q48 (2SD1469) use BR 50, which is what Ebers–Moll gives for the ~6 mV Vce(sat) at Ic/Ib = 10 that Lemus models.cir attributes to the 2SD1469 sheet. That sheet was not checked here; the arithmetic was. The previous 150 was borrowed from the 2SC2878. The choice changes the snappy level by about 2×, and the real-unit point below does not decide between them. The 2SA1115's Cjc 6p (next item) and Br 1 are guesses.
- **Q41 turn-off (ENV5's length)**: when Q39 releases, D58 leaves Q41's base floating, and D58's capacitance kicks the base off. In ngspice, once the gated line has fallen ~2.5 V, Q41 conducts again as a Miller integrator through its Cjc, so C73 looks β·Cjc ≈ 1.5 nF larger. At code 10 the line never falls that far and ENV5 lasts ~0.2 ms (C73·R280). At code 47 it lasts ~0.6 ms. The Rust model reproduces this with a 2.5 V threshold taken from the ngspice runs. The real duration depends on the guessed capacitances and on how the 2SA1115 actually switches.
- **TONE direction**: position 1 = most resistance = longest ENV4 decay.

## p.9 oscillogram (shape check, nothing fitted)
"Observed at MULTI OUT jack with all knobs set to center", 2 ms/div. Model (noise off): the first swing is negative, as drawn, and the first 20 ms hold about five beat cycles. With/without accent on the drawing is about 1.9× peak to peak; the model gives 2.8× at code 21 and 6× at code 47 against code 10. The drawing's "with accent" therefore matches a low TOTAL ACCENT. The model's output carries the VCAs' base current as an envelope-shaped negative offset, which the jack's coupling would remove.

## Stubbed
- **NOISE**: the shared LFSR (`noise.rs`). ngspice references use a constant 7.5 V (noise off) or `trrandom` uniform 7.5 ± 13 V at 3.333 µs (300 kHz, the LFSR's 7.5 V deviation).
- **TRIG and the DAC** are ideal sources: TRIG 5 V for 2 ms, the DAC at 5 V·code/63 behind 2.54k from the start of the run.

## Snappy at the C78/R294 node vs a real unit
The RE-909 builders report about 1.7 Vpp there on a real TR-909 (knob and accent settings not stated). The model, with real noise, gives (Vpp in each window after the hit):

| setting (code 10) | 0–2 ms | 2–3 ms | 3–20 ms | 20–100 ms | 100–200 ms |
|---|---|---|---|---|---|
| SNAPPY 1, 2SD1469 BR 50 (adopted), ngspice | 0.89 | 2.38 | 2.79 | 2.74 | 0.94 |
| SNAPPY 1, BR 50, Rust | 1.19 | 2.65 | 2.68 | 2.38 | 0.72 |
| SNAPPY 0.5, BR 50, Rust | 0.60 | 1.32 | 1.34 | 1.19 | 0.36 |
| SNAPPY 1, BR 150 (old value), ngspice | 1.86 | 4.79 | 4.25 | 4.80 | 1.51 |

At code 47 and SNAPPY 1 the node reaches 14 Vpp in the ENV5 burst and about 6 Vpp after it (Rust, BR 50). The real unit's 1.7 Vpp sits roughly the same ratio from BR 50 at SNAPPY 0.5 (~1.3) as from BR 150 at SNAPPY 0.5 (~2.4). BR 150 reaches 1.7 Vpp at SNAPPY ≈ 0.35. Without the unit's knob and accent settings the point does not settle the gain. BR 50 is kept for its Vce(sat) derivation.

## Snappy 2–8 kHz decay: no misread value; ENV5's length is the open candidate
A fit to a recording of a real TR-909 (TONE at its 1.0 end stop) shows the 2–8 kHz band 8–12 dB down at 35–50 ms; the model gives 0 to −2 dB. Measure: band power (5 ms Hann frames) at 35–50 ms relative to 5–15 ms, TUNE 0.71, SNAPPY 0.5, LEVEL 0.5, code 10.

| | 15–25 ms | 25–35 ms | 35–50 ms | 50–80 ms | 80–120 ms |
|---|---|---|---|---|---|
| ngspice, TONE 1, both paths (3 seeds) | −0.6…+1.1 | −0.7…+1.6 | −2.1…+0.9 | −3.5…−1.6 | −6.7…−5.1 dB |
| ngspice, TONE 1, Q47 path only (Q48 opened) | −5.0 | −8.3 | −13.0 | −15.8 | −19.7 dB |
| ngspice, TONE 1, C73 ×100 (test, not adopted; 3 seeds) | −2.3…−3.7 | −4.0…−5.7 | −6.3…−7.4 | −8.9…−10.3 | −12.4…−14.2 dB |
| Rust, TONE 1 (8 seeds) | −0.2 | −0.8 | −1.3 | −2.4 | −6.2 dB |
| Rust, TONE 0 (8 seeds) | −0.3 | −1.8 | −4.7 | −12.8 | −54.9 dB |

The band rides ENV4 through Q48: IC40a's low-pass peaks there (8.5 kHz, Q ≈ 1.9). ENV5 (C73 470p × R280 220k) is over within a millisecond, so the Q47-only row is the body's 2–8 kHz content. The scan confirms every value on that path: C81 to IC40a's output, C84 220p to ground, C75/C76 "0.0022µ ×2", C73 470P, D64 fed from the Q41 line, Q43's collector on Q47's base. Q42's network also reads as modelled on the scan and in Lemus (R256 1M, C68 0.0068µ, D61, D60); it shapes ENV4's charge over the first ~10 ms, not its decay.

ENV4 cannot produce the recording's shape: the fit already sits at the longest TONE, and even TONE 0 gives only −4.7 dB at 35–50 ms. Lemus's AudioRealism unit also has a long ENV4 (snappy t-20 86/182/225 ms at TONE 0/0.5/1, with VR7 fitted +20 % longer). The recording instead looks like a unit whose 2–8 kHz rides a fast path on top of ENV4. The open candidate is ENV5 lasting milliseconds rather than ~0.2 ms: a C73 ×100 test (ENV5 ≈ 10 ms) moves the band to −6 to −7 dB at 35–50 ms, toward the recording's −8 to −12. ENV5's length hinges on how Q41 turns off (the guessed 2SA1115 Cjc and reverse beta, above), which is device behaviour, not a printed value. Nothing changed.

## Lemus cross-check (Lemus ro-drums-909-v0.2.14 sd.cir)

| item | this reading (400 dpi scan) | Lemus | verdict |
|---|---|---|---|
| ×3.13 accent amp / ×−0.1 amp | IC34b / IC34a | X34B / X34A | agree (Lemus labels the scan's way) |
| Q41 gate: PNP, emitter ACC, base R257 + D58 to Q39 collector, collector to D64/D67/D68 | read | same | agree |
| Q42: PNP, R256 1M to C68/D61 node, D61 to Q39 collector, D60 to ENV4 | read | same | agree |
| R254 return | IC34a output | IC34a output | agree |
| Q40 line between hits | floating | floating | agree |
| R258 | not printed; 1M by symmetry with R267 | 1M | agree, still inferred |
| R278 | 2.2k (the old scan read 22k) | 2.2k | agree |
| Q50/Q51/Q47/Q48 orientation | collector on the 47 Ω node, emitter to the virtual ground | same | agree (the old reading had them reversed) |
| R248 / C69 / VR7 | 470k / 0.01µ +3 % / 500k | printed values, plus per-unit fits (C69 +3.5 %, VR7 600k) | C69 offset adopted, close to Lemus's +3.5 % fit but chosen as the centre of the model's lock band (see above); VR7 fit not adopted |
| D57 RD18JB2 | modelled | left out (rails stay under 11 V) | equivalent |
| 2SD1469 BR | 50 (adopted; Lemus's Vce(sat) figure, arithmetic checked) | 50 (from Vce(sat)) | agree; the old 150 is dropped |
| 2SC2603 for Q50/Q51 | BR 6 | BR 6.5 "(S)" selected, fitted | fitted value not adopted |
| Op-amp | ±13.5 V, ~1 V/µs | ±13.5 V (±14 V for comparators), 2.2 V/µs | ±14 V comparators give 179 / 260 Hz (printed C69); not adopted |
| Jack-board load (R503, C502, R504/R505) | not modelled (outside this voice) | modelled | out of scope |

## Rust vs ngspice (noise off, all knobs 0.5, C69 +3 %)
| | ngspice | Rust |
|---|---|---|
| IC36 rail end of TRIG / +10 ms | 4.095 / 2.439 V | 4.089 / 2.433 V |
| VCO-1 / VCO-2 mean 2–20 ms (bend) | 229.5 / 366.1 Hz | 234.1 / 376.2 Hz |
| VCO-1 / VCO-2 mean 100–300 ms (rest) | 180.6 / 270.6 Hz | 183.9 / 275.7 Hz |
| VCO ratio | 1.499 | 1.499 |
| out RMS 2–5 / 5–10 / 10–30 / 30–100 ms, code 10 | 0.352 / 0.446 / 0.239 / 0.0681 V | 0.334 / 0.450 / 0.238 / 0.0669 V |
| out peak, codes 10 / 21 / 47 | 0.686 / 1.870 / 3.997 V | 0.666 / 1.870 / 4.033 V |
| ENV4 at 5 / 50 / 100 / 200 ms, code 10 | 2.00 / 1.61 / 0.95 / 0.37 V | 2.00 / 1.63 / 0.98 / 0.42 V |
| ENV5 at 2.1 / 2.3 / 2.6 ms, code 47 | 8.17 / 4.41 / 1.85 V | 6.91 / 4.76 / 2.68 V |

With noise (ngspice: uniform source at the LFSR's 7.5 V deviation; Rust: `NoiseGenerator`), code 10, out RMS 2–5 / 5–10 / 10–30 / 30–100 / 100–200 ms:
SNAPPY 1: ngspice 0.431 / 0.495 / 0.332 / 0.180 / 0.036 V, Rust 0.430 / 0.519 / 0.329 / 0.163 / 0.035 V. SNAPPY 0: ngspice 0.355 / 0.450 / 0.241 / 0.068 / 0.007 V, Rust 0.338 / 0.454 / 0.240 / 0.067 / 0.007 V.

The model's VCOs run 1–5 % sharp: the ngspice comparators slew at 1 V/µs, and Q39/Q40 release the line ~50 µs after TRIG ends, whereas the model switches at once. The bend's early cycles show it most.
