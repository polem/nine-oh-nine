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

- Table 2 is 0x02 at index 0, so its code there is 1, not 0. Only MIDI velocity 1 reads it.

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

## MIDI IN

The receive interrupt (vector 0x0028 → 0x162F) takes one UART byte at a time through a state machine whose state is RAM 0xFF6B; data bytes dispatch through the table at 0x165A, status nibbles through 0x1683. Settings: 0xFF41 receive channel (9, channel 10, at power-up, 0x02FF), bit 2 of 0xFF66 OMNI OFF (clear at power-up), 0xFF74 the channel count M (1, 0x0305).

- **Real time** (0x163F): F8 reaches the clock only in TEMPO MODE MIDI (0x1644, 0x17BD). FA sets the START flag the panel key sets (0x17C5); FB the STOP/CONT one, unless a Song Position Pointer fell past the track's end (0xFF70 = 0xFF, 0x17C9); FC the stop flag (0x17E4). In MIDI mode START and CONTINUE also stop the interval timer (0x17D0), so the machine waits for the first F8. FF (System Reset) is only echoed to MIDI OUT (0x0D08) and does nothing else, like F9, FD and FE.
- **Note On** (0x16A3): 9n is taken with OMNI ON, else when n − channel < M, unsigned (0x16AC–0x16B8). The key byte is stored, the velocity byte fires, and the state returns to the key: running status (0x172A). Keys outside 35–51 and velocity 0 are dropped (0x172D–0x1736). Note Off and every other channel message leave the state idle, so their data bytes are ignored.
- **Key map**: a 17-byte table at 0x173B, one byte per key from 35, low 3 bits the accent latch, high nibble the trigger bit. It matches p.15.
- **Velocity → accent** (0x174C–0x1760): the latch byte is `table[velocity >> 1]`, the 0x1F80 curve for latches 0–5 (BD, SD, LT, MT, HT, RS/CP), the linear 0x1FC0 table for the hi-hat and cymbals. The velocity takes the place of the sequencer's base + t: code = table[v >> 1] >> 1. Velocity 80 (0x50) gives a strong unaccented step's code, 50 (0x32) a weak one's, 64 (0x40) a cymbal's; 127 gives 63 on every voice, above the 47 or 55 the sequencer reaches. The trigger bit is ORed into 0xFF08 (BD..HT) or 0xFF09 (RS, CP, hi-hat, cymbals) for the scan interrupt to send (0x1761–0x177D), so a MIDI note goes out like a key hit. The closed hi-hat sets the select bit with its trigger (byte 0x0C at 0x1287), the open one clears it (0x1774): of the two, the last received sounds.
- **Mode messages** (0x16BC, 0x1787): Bn is taken only on the set channel, OMNI ON or not. 124 and 125 with value 0 turn OMNI off and on; 126 sets M to its value, 0 counting as 1; 127 with value 0 sets M = 1. Other controllers are ignored, the state staying on the controller number.
- **Panel**: holding SHUFFLE/FLAM in track play shows the channel, 0 for OMNI (0x048B); a main key sets it, OMNI off, M = 1 (0x047B–0x0488). SHIFT + TEMPO MODE cycles INT → MIDI → DIN (0x147B).
- **Timing Clock** (0x17F8): each F8 resets the free counter ECNT, ticks the sequencer (0x12A8) and counts a tick owed in 0xFF5B. The timer interrupt (0x010B) pays an owed tick at ETM1 = half the last F8 interval (0x1804: ECNT / 2), a quarter when the previous tick is still owed. So the 48 ticks per quarter follow the 24 clocks, every odd tick interpolated from the last interval. START and CONTINUE leave the count at 0xFF (0x0C88), so the first F8 reuses the stored interval.
- **Song Position Pointer** (0x16F8–0x1715): taken when stopped (bit 6 of 0xFF64) and, per p.15, in track play (bit 7 of 0xFF63); stored at 0xFF51 as 14 bits. The main loop (0x050F → 0x1A6E) walks the track adding each measure's last step × MIDI clocks per step, 6, 3, 8 or 4 by scale (table 0x1B53), finds the measure, step and remainder, and CONTINUE plays from there. Past the end it sets 0xFF70 = 0xFF, refusing CONTINUE, unless bit 5 of 0xFF2E is set, when it walks the track again (0x1B28). That bit was not identified; the model always refuses.
- **Song Select** (0x1719, 0x11D6): taken when stopped; 0..7 pick the bank (bit 2) and track (bits 0–1) and enter track play; higher numbers are dropped.
- **Not modelled**: System Exclusive (bank transfer), MIDI OUT and its echo of what is received, DIN sync (DIN mode stops the clock), and the owed ticks a MIDI stop lets play out (0x17EA).
