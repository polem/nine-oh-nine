# Fidelity audit — every sound against the electronics

Two separate questions per voice:
1. **Rust vs netlist**: does the Rust model reproduce the ngspice simulation of the netlist? Checked by the reference tests.
2. **Netlist vs machine**: does the netlist reproduce the real circuit? Limited by the 1984 scan: each read, inference and stub is listed in that voice's `*-reading.md`.

A sound is only as faithful as its weakest link. Status as of 2026-12-16.

## Per voice

| Voice | Rust vs ngspice | Netlist gaps that change the sound |
|---|---|---|
| Bass drum | pitch 56.0 vs 55.0 Hz (op-amp slew in ngspice), envelope within 1–4 %, noise-free click within 5 % | accent gate (Q2, IC11b…) stubbed as a fixed level; integrator reset Q7/Q11 stubbed as a 200 µs switch; Q10 PNP, R27 → +15 V, R8 → −15 V inferred |
| Snare | within 1–3 % (pitch slightly sharp, same slew cause) | **rest pitch depends on the unreadable Q40 trigger-line pull** (191/267 Hz as read, 147/216 Hz if pulled to −15 V); ENV4/ENV5 sources stubbed (sets the snappy burst); R248, R258 values inferred |
| Low / mid / high tom | pitch within 0.3 %, level within 2 % | tom-noise burst gate (Q33/Q34) not modelled; reset pins and trigger-line roles inferred; **C95/C97 swap on the high tom is a known service-notes error (RE-909 notes) to check** |
| Rim shot | resonances within 1 %, level 4–7 % low in 2–10 ms | F1/F2 shunts to ground inferred; envelope rest level 0.22 V vs 0 V |
| Hand clap | filters and reverb tail within 1–3 % | **multi-hit generator (IC29, Q38, Q40, C65) not traced: 3 hits × 10 ms, 3 ms decay, 50 µA are guesses**; output level follows from that guess |
| Hi-hat, crash, ride | ROM clocks within 0.05 %, levels and envelopes within 1–4 % | **no ROM dumps: a stand-in synth plays, not the 909 sound**; ROM DAC bit weights inferred from the RM0621 row order; 4011UB clock 76 kHz vs p.5's "about 60 kHz" |
| Noise (shared) | n/a | taps unreadable: x³¹+x²⁸+1 assumed; clock 455 kHz by formula vs ~300 kHz reported on real units |
| Accent (all voices) | n/a | DAC (RM0621) and per-voice gates not traced: one fixed level, 6 V + 6 V × TOTAL ACCENT |

## What "100 % faithful" needs

- **A cleaner schematic** for the unreadable blocks above (secondary sources being collected: Electric Druid's noise analysis, the RE-909 replica's corrections to the service notes, clap analyses).
- **ROM dumps** of PC42/PC43/PC44 for hi-hat, crash and ride. No circuit work replaces them.
- **Measurements of a real unit** to settle component tolerances and the op-amp slew question; the scan gives nominal values only.
