# Hand clap schematic reading — open points

Source: TR-909 service notes (Jun 15 1984), page 11, grid H–J / 11–16. Neither p.6 nor p.7 describes the hand clap.

## Read
- **Trigger front end:**
  - IC26a buffers ACC with gain 1 + R212/R206 = 3.1. R496 100k is surface-mounted up to SN 371499.
  - Q33 is driven from TRIG through R215 22k, with R216 10k to ground. It pulls Q36's base (R211 10k, R210 22k) low.
  - Q36 then switches the accent level onto the R213/R214 22k divider.
- **Band-pass IC26b:** multiple feedback. NOISE → R208 47k → a node with R209 10k to ground. C42 4.7n goes from that node to the inverting input, C43 4.7n to the output, and R207 150k from the output back to the inverting input. Closed form: 963 Hz, Q 2.1, gain −1.6.
- **Clap path:**
  - IC26b → C56 0.022µ → R202 39k → BA662A (IC30) pin 2. R201 1k goes to ground, and R236 1k sits on the other input.
  - The output (pin 6) is loaded by R237 82k and coupled by C58 1n into the summing node of the output op-amp.
  - The Iabc input (pin 9) comes from a collector of the Q38 pair. Q38's tail is R235 15k. One base is fed from ENV1 through Q40/R224 470k/R238 15k; the other comes from the TM 10k(B) trimmer through R494 47k, with R230 2.2k.
- **Reverb path:**
  - IC26b → C55 0.47µ → R204 1k → C57 0.47µ to ground → R205 3.3k → R203 47 Ω, which is Q37's emitter node.
  - The Q37 base is fed by D32 → C59 0.1µ → R233 470k → C61 0.1µ (D33 to ground) → R234 470k.
  - Q37's collector goes into the summing node.
- **Output:** LEVEL is VR20 50k(B), the feedback of the summing op-amp. Its reference number is unreadable ("IC2?a").

## Inferred, not read
- **The BA662A (vari-conductance amplifier) is modelled by its function, as an OTA:** Iout = Iabc·tanh(Vin/2VT). The R202/R201 1/40 attenuator in front of it fits that reading.
- **D32 is fed from Q36's collector.** The trace runs down the left edge of the block. The pulse feeding D32 must go positive during TRIG, otherwise the reverb envelope never charges.
- **C57 is read as 0.47µ, an electrolytic marked 50 V.** That makes R204/C57 a ~340 Hz low-pass on the reverb path, which gives a darker tail.
- **The summing op-amp, IC26a and IC26b are modelled as M5218s.**

## Stubbed (not yet traced)
- **The multi-hit generator is replaced by a behavioural Iabc for the BA662A:** 3 hits, 10 ms apart, each decaying with a 3 ms time constant, 50 µA peak (`HITS`, `HIT_GAP_SECONDS`, `HIT_DECAY_SECONDS`, `IABC_PEAK`). The stub covers:
  - IC29 (AN6912) a–d, with C62 0.027µ, R229 1M (dashed box), the R219/R217/R218 4.7k ladder, R220 82k, D34, C65 0.47µ (ENV1) and R225 1M;
  - R227 2.7k, R228 5.6k, C63 220p, C64 1n, R226 68k, D35, R221 18k, R222 and Q40/R223 330 Ω;
  - the Q38 pair.

  **None of the stub's numbers is traced.**
  - The AN6912's pin numbers match the LM339 quad comparator: outputs 1/2/13/14, pin 3 Vcc, pin 12 ground.
  - However, pin 3 and the top of R219 carry the glyph that marks ground elsewhere (R209, R397). The bottoms of R214 and R218 and the anode of D35 end in the arrow stubs that BD used for rails.
  - Both readings fail:
    - The comparators running between 0 V and a negative rail contradicts the positive-going D32 charge.
    - Running between 0 V and +15 V leaves the Q40/C65 loop without an oscillation.
  - C62 with R229 1M (about 27 ms) is probably the gate that limits the hit count. Taking the ladder as dividing 15 V by thirds, the gate lasts about 30 ms, which fits three hits 10 ms apart.
  - `IABC_PEAK` is chosen to keep the BA662A output linear (about ±2 V on R237). The real value depends on how Q38 steers R235's tail current, which is about 1 mA if R235 returns to +15 V.
- **Trigger front end (IC26a, Q33, Q36):** replaced by a `vacc` pulse at Q36's collector during TRIG (`accent_volts` in Rust, default 10 V), the same accent stub as BD.
- **NOISE:** the shared LFSR in Rust. The netlist uses a deterministic 7.5 V DC plus a 1 V test sine at 960 Hz that starts at the hit (`ntest`). A commented `trrandom` line is the random alternative. All the references come from the sine run, so the envelopes can be compared sample by sample.

## Rust model versus ngspice
- **D32 charging C59 uses the exact solution of the ideal diode-into-capacitor equation.** D33 is left out because C61 never goes negative.
- **Q37's emitter sees the R205/R203 Thevenin of C57's voltage.** Q37's own load on C57 is ignored, as BD does for Q12/Q6.
- **The band-pass centre cannot be measured at the output on its own.** The clap path adds C58's ~1.9 kHz high-pass and the reverb path the ~340 Hz low-pass. The test therefore compares the response of the first hit at 480, 960 and 1920 Hz.

| test sine 960 Hz, LEVEL 0.5 | ngspice | Rust |
|---|---|---|
| RMS 0–2 / 7–9 / 10–12 / 17–19 / 20–22 ms | 0.121 / 0.051 / 0.186 / 0.125 / 0.209 V | 0.121 / 0.052 / 0.191 / 0.125 / 0.215 V |
| RMS 40–80 / 80–150 / 150–300 ms | 0.163 / 0.116 / 0.053 V | 0.163 / 0.116 / 0.054 V |
| first hit RMS 0–2 ms at 480 / 1920 Hz | 0.0406 / 0.1045 V | 0.0407 / 0.1043 V |
| peak with noise | 0.85 V (`trrandom`) | 0.73 V (LFSR) |
