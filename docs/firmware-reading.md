# Firmware reading — accent, clock, flam and trigger timing

Source: a disassembly of the CPU firmware (µPD7811, 12 MHz crystal) of the user's own TR-909, v4.0. Addresses are v4.0 ROM addresses; v1 holds the same tables and code a few bytes earlier (checked for the tables, tempo divider, shuffle and guide). No firmware code is in the repository; the 0x1F80 table is, as a cited constant.

## Accent

- **DAC code** = latch byte >> 1. Eight latch bytes live at RAM 0xFF00–0xFF07 (BD, SD, LT, MT, HT, RS/CP, HH, CR/RD) and are copied to the latches with the two trigger bytes on every scan interrupt (block move at 0x02B4). A latch byte changes only when its voice fires, so it holds its last code.
- **t** = A/D(TOTAL ACCENT) >> 3, 0..31, stored once per step at 0x095F–0x096E, and only when the step's total-accent bit is set (else 0). Every code adds it to a base: `code = table[(base + t) >> 1] >> 1` (0x121D).
- **BD, SD, LT, MT, HT**: 2 bits per step (`sub_1216`). 01 strong, base 0x50 (0x121B); 10 weak, base 0x32 (0x1228); 11 flam. Table 1 at 0x1F80 is curved: weak gives 10 → 21 as t rises, strong 21 → 47. Total and instrument accents add; there is no max. Byte 0x1FAB is 0x28 between 0x30 and 0x36, so strong dips from 24 to 20 at t = 6–7: kept, it is in the ROM.
- **RS, CP**: one bit each, base 0x50, table 1: 21 → 47 (`sub_122D`, 0x0264–0x026A). They share one latch (DE stepped back at 0x0268).
- **Hi-hat**: two bits (0x026D–0x028B), table 2 at 0x1FC0, which is linear (code = index):
  - bit 4 alone: base 0x50, select set: closed, strong, 40 → 55
  - bit 5 alone: base 0x32, select set: closed, weak, 25 → 40
  - both: base 0x40, select cleared: open, 32 → 47
  
  A first reading had bit 4 alone and both swapped; the listing reads as above (SLRC skips on carry). Select set = closed is inferred from p.5. The model keeps CH and OH lanes, so a step with both plays the open hi-hat.
- **Crash, ride**: one bit each, base 0x40, table 2: 32 → 47 (0x028E–0x02A1). They share one latch (DE stepped back at 0x0297).
- **Guide**: the click writes the RS/CP latch with byte 0x2D (code 22, 0x08D9) or 0x0F (code 7, 0x0902, 0x0921). Which beats take 0x2D was not traced; the model gives it to the bar's first beat.
- **Not read**: the TOTAL ACCENT pot taper and the A/D reference. The model maps the knob linearly onto 0..255. The accent of hand-played keys was not traced; the model uses the step bases with t = 0.

## Clock and tempo

- 48 ticks per quarter. Step lengths: 16th 12, 32nd 6, 8th triplet 16, 16th triplet 8 ticks (0x0908–0x094B).
- TEMPO gives T = 1..254 and the display shows T + 36 (0x146C), 37..290.
- Tick period ETM1 = floor(1099138 / B) µs with B = ((T × 225) >> 8) + 32 (0x1432: ×0xE1, +0x20, 0x10C582 / B). The real tempo 60e6 / (48 × ETM1) differs from the display by −0.84 to +0.38 BPM; display 120 plays 119.42 BPM.
- Shuffle s = 0..6 (keys 1–7). 16th scale: an even step lasts 12 + s ticks, the odd one after it 12 − s (0x093F: VV:46 + 0x0C). 32nd scale: the even step lasts (12 + s) >> 1 (0x0946), the odd one the rest. No shuffle in the triplet scales. An even-indexed last step is not lengthened.

## Flam

- Level N = 0..7: keys 9–16 give 0–7, key 8 also gives 7 (0x0C08–0x0C13, VV:3F).
- Only BD, SD, LT, MT, HT, in state 11. The weak note fires on the step; the strong one after a countdown loaded with N + 5 at every step (0x0997, VV:5C).
- The countdown steps on HT..RD interrupts only (0x0226–0x0229). HT's strong note goes out when it runs out (0x022C), BD..MT's on a BD..MT interrupt that sees 0 (0x0246–0x024C). With P the scan interrupt period, that is 2(N + 5)·P for HT, and 2(N + 5)·P or 2(N + 4)·P for BD..MT, depending on which group's interrupt follows the step: about 19.2 ms at N = 0 to 46 ms at N = 7, independent of tempo.

## Trigger timing

- Triggers go out on the scan interrupt, period P ≈ 1.92 ms, alternating: BD..MT on one (0x02A2), HT..RD on the next (0x025E). So a step's hits land 0–3.84 ms late, the two groups one interrupt apart. P is the reading's figure; its timer setup was not re-derived.
- Each voice keeps its own 2 ms TRIG width.
- The model runs this scan clock free from the machine's start and fires each hit on its group's next interrupt.
