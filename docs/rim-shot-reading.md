# Rim shot schematic reading — open points

Source: TR-909 service notes (Jun 15 1984), page 11, grid H–J / 5–10. Neither p.6 nor p.7 describes the rim shot circuit. The p.7 change table lists: R417 changed from 12k to 3.3k from SN 415300 ("more realistic sound"); R495, R392 and R393 changed under "RIM SHOT/TRIG OUT (TAPE SYNC)".

## Read
- **Front end:** TRIG → C111 0.018µ → node X. From X, R399 22k goes to Q63's base (R398 10k to ground). Also from X, D89 feeds the R396/R395 22k divider. The midpoint of that divider drives the + inputs of all three resonators.
- **Accent gate:** IC48b buffers ACC with gain 1 + R406/R397 = 3.1. Its output is Q64's emitter (R402 1M from emitter to base). When Q63 conducts it pulls Q64's base low through R400 47k and D90. Q64 then charges ENV (C119 0.047µ) through R401 2.7k.
- **Resonators:** non-inverting op-amps, each with a bridged-T in its feedback: two capacitors in series, a 2.2k shunt to ground, and a bridge resistor.
  - F1 = IC48a: C113 and C112 0.01µ, R394 2.2k, R407 470k.
  - F2 = IC49a: C116 and C115 0.027µ, R411 2.2k, R414 330k.
  - F3 = IC49b: C118 and C117 0.0047µ, R404 2.2k, R416 470k.
  - Closed form, f0 = 1/(2πC√(R_bridge·R_shunt)): 495, 219 and 1053 Hz.
- **Mix:**
  - R408 12k (F1), R415 12k (F2) and R417 (F3) join at one node. D91/D92 are antiparallel from that node to ground.
  - The signal then goes through R423 12k to the Q65 node, with R418 680 Ω to ground.
- **VCA and output:**
  - Q65 has its emitter on the R418 node, its base fed from ENV through R403 1M, and its collector on IC50a's virtual ground.
  - LEVEL is VR19 100k(B), with C120 220p across it.
  - IC50b follows: a high-pass made of C121 and C122 (0.01µ each) and R420 220k. R422 22k returns from the C121/C122 junction to the inverting input. The gain is 1 + R421/R419 = 2.
  - The voice output is taken at IC50b's output.

## Inferred, not read
- **D89 points from X towards R396.** Rendered pixel by pixel, the symbol has the same orientation as D90. The only orientation in which D90 works is conducting downwards. So the resonators are kicked on the TRIG rising edge.
- **The F1 and F2 shunt resistors (R394, R411) return to ground.** Only F3's ground symbol is legible. F2's reference number is partly unreadable.
- **Q65 has the same saturated voltage-controlled-resistor form as BD's Q12 and Q6.** The pins are not labelled.
- **R417 is 3.3k (later boards).** The 12k value applies to units before SN 415300.

## Stubbed or left out
- **The accent level at IC48b's output is a DC source, `vacc`** (`accent_volts` in Rust, default 10 V), as BD does. ACC itself is a held level from the RM0621 arrays.
- **The TRIG OUT driver is not modelled.** It consists of Q66, Q67, R392, R393, R409, R410, R495, R412, R413 and C114, and is fed from the excitation line. It drives the DIN jack, not the audio path. On later boards R392 and R393 are 1M, so its load on the excitation is negligible.
- **C109 and C110** are supply decoupling and are not modelled.

## Rust model versus ngspice
- **Q63 is a switch.** It stays on while its unloaded base divider exceeds the Vbe at which it can
  still sink Q64's base current: (accent − ENV)/(R401·β) + VBE/R402. While it is on, Q64 is
  saturated. A fixed 0.65 V threshold instead cut the ENV peak to 8.9 V, against ngspice's 9.51 V.
- **C111 and C119 are integrated with 8 substeps per sample**, because their time constants are about 0.1 ms.
- **Each resonator switches between two linear state-space models.** In linear mode the inverting input follows the drive. In saturated mode the output is held at the ±13.5 V rail. F1 and F3 hit the rail on every hit, in ngspice as well.
- **The D91/D92 node uses the previous sample's Q65 emitter voltage** for the R423 return current. That voltage is about 5% of the node voltage.

| | ngspice | Rust |
|---|---|---|
| resonances (40 ms DFT) | 221 / 490 / 1046 Hz | 220 / 485 / 1044 Hz |
| ENV (C119) peak | 9.51 V | 9.52 V |
| output peak (LEVEL 0.5) | 5.22 V at 5.35 ms | 4.94 V at 5.44 ms |
| RMS 0–2 / 2–10 ms | 2.621 / 2.273 V | 2.565 / 2.172 V |
| RMS 10–20 / 20–40 / 40–80 ms | 1.555 / 0.381 / 0.0245 V | 1.611 / 0.394 / 0.0252 V |

- **Open gap: the model is 4–7% low between 2 and 10 ms.** In that span F1 and F3 sit on the rails. The likely cause, not verified: the model leaves a rail abruptly, while ngspice's diode clamp leaves it softly.
- **ENV rests at 0.22 V in ngspice, from Q64 leakage; in the model it rests at 0 V.**
