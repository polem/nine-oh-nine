# BD schematic reading — open points

Source: TR-909 service notes (Jun 15 1984), page 11, grid L–N / 6–14. Crops in `crops/`.

## Inferred, not read
- **Q10 is PNP** (2SA1115): the arrow is unreadable; only a PNP makes the VCO loop oscillate with the negative CV from IC12a.
- **R27 1.5M goes to +15 V**: the arrow could be either rail; +15 V gives the expected ~55 Hz rest pitch.
- **R8 10k returns to −15 V**: Q9 has no DC bias; with R8 to ground the follower cuts off the ringing click.
- **Q12 and Q6 run saturated as voltage-controlled resistors** (emitter on the 47 Ω node, base from ENV via 470k, collector into IC11a virtual ground). The transistor reverse beta (Br=6) sets their gain and is a model guess.
- **IC12a/b and IC13a/b modelled as M5218 op-amps**; IC12 could be a TC4069UB used linearly (the snare text describes that trick for IC36).

## Ambiguous reads
- **R34** is labelled twice: 100k at Q5/D5 is R34; the 470k near Q12 is another resistor (probably R54).
- **R8 10k / R44 22k** next to ATTACK: read as R8 = Q9 emitter load, R44 = series after C11 into the mix node.
- **R495 150k**: the revision note says "SN up to 371499, surface mounted" — whether later units have it is unknown.

## Stubbed (not yet traced)
- Q1 front end is modelled (R1, R2, R3, R4, R11, C6, D4): TRIG 5 V / 2 ms (p.5) pulls Q1 collector (qc) from 6.6 V to 0; qc drives R5 (click).
- Q2 + accent network (IC11b gain 1+R37/R38 = 3.1, Q3, Q4, Q5, R32, R33, R39, D5, D6, R18, R20, C7): no self-consistent read of Q2's polarity/supply; replaced by a `vacc` pulse during TRIG feeding ENV3, ENV1, ENV2. ACCENT itself is a held DC level from resistor array RM0621 (p.5).
- Q7 differentiator, Q11 reset, D12/R48: replaced by a 200 µs switch across C14.
- NOISE source (shared 4006 LFSR): replaced by uniform random ±7.5 V at 50 kHz.
- R6 22k return taken as ground; ENV2 charge taken from the `vacc` stub via R41 (its real source net is unresolved: Q1 collector or the D6/R20/C7 accent branch).
- ENV1 side branch D8 / R36 / R22.

## Click level
The ngspice run now settles 200 ms before the hit (`uic` starts every capacitor at 0; an unsettled C11 put a
-1.9 mV offset on Q6's emitter, which ENV2 turned into a fake 170 mV click).
Settled, the noise-free click is 22 mV peak at TRIG release against a 2.35 V body; with noise it reaches a few
hundred mV over 1-6 ms. R495 150k (early serials) is not modelled.
