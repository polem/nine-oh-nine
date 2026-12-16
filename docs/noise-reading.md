# Noise generator reading — open points

Source: p.11 "NOISE" (grid D–E / 11–13) and p.6 "NOISE".

- **Clock**: IC31a/b (4070) two-gate astable, R184 10k, C47 100p (±20 %), R185 33k input resistor. 1/(2.2RC) gives 455 kHz; Electric Druid gives ~300 kHz for real units (4070 delay at 15 V). Model: 300 kHz.
- **Register**: IC32 + IC33 (4006). Electric Druid: 31 of the 36 stages are used (the notes' "32 stages" is inaccurate); the output stage is a delayed copy of stage 31, 0/15 V.
- **Feedback taps**: stages 13 and 31 (Electric Druid), x^31 + x^13 + 1, maximal length (period 2^31 − 1 clocks, about 2 hours at 300 kHz). My literal read of the scan (stages 12 and 28) gave a ~1 ms cycle and was wrong.
- **Power-up**: D48 / IC31d with C46 4.7µ, R186 100k hold the input high for ~0.5 s, filling the register with ones.
- At audio rate the model averages the clocked bits over each sample.
