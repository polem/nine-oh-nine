# Noise generator reading — open points

Source: p.11 "NOISE" (grid D–E / 11–13) and p.6 "NOISE".

- **Clock**: IC31a/b (4070) two-gate astable, R184 10k, C47 100p, R185 33k input resistor → ~455 kHz by 1/(2.2RC). Gate delays at 15 V make the real clock somewhat lower.
- **Register**: IC32 + IC33 (4006) chained to 32 stages (manual text). Output from IC33's last stage, 0/15 V.
- **Feedback taps: unresolved.** Read literally, IC31c takes IC32 pin 6 and IC33 pin 6 (stages 12 and 28): x^28 + x^12 + 1 = (x^7 + x^3 + 1)^4, which repeats every ≤508 clocks (~1.1 ms, a ~900 Hz buzz). The manual describes a long cycle, so the read is probably wrong. The model uses x^31 + x^28 + 1 (maximal length, one XOR) until a better scan or a measured unit settles it.
- **Power-up**: D48 / IC31d with C46 4.7µ, R186 100k hold the input high for ~0.5 s, filling the register with ones.
- At audio rate the model averages the clocked bits over each sample.
