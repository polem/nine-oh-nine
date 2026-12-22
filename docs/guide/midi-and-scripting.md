# MIDI and scripting

## Play it over MIDI

The app creates a MIDI destination named **nine-oh-nine**. It listens on every channel until you choose one: in track play,
click **SHUFFLE/FLAM**, then a key from 1 to 16.

| Voice | Notes |
|---|---|
| Bass drum | 35, 36 |
| Rim shot | 37 |
| Snare drum | 38, 40 |
| Hand clap | 39 |
| Low tom | 41, 43 |
| Closed hi-hat | 42, 44 |
| Mid tom | 45, 47 |
| Open hi-hat | 46 |
| High tom | 48, 50 |
| Crash | 49 |
| Ride | 51 |

Velocity sets the accent level. Note-off messages are ignored.

## Follow an external clock

This is about the app. The plugin [follows its host](../plugin#follow-the-host) instead.

Click **SHIFT**, then the key labelled **TEMPO MODE**, to move from the internal clock to MIDI clock. The next step
is DIN sync, which is not implemented: the clock stops there. Do it once more to return to the internal clock.

To play a MIDI file to the running app, add `--clock` if you also want to send it start, stop and clock messages:

```bash
cargo run --release -p tr909_app --bin midi_play -- examples/tr909_house90.mid
```

## Control it from a script

The app reads text commands from a named pipe:

```bash
mkfifo /tmp/tr909
TR909_CONTROL=/tmp/tr909 cargo run --release -p tr909_app --bin tr909
```

Then, from another terminal:

```bash
echo "row BD x...x...x...x..." > /tmp/tr909
```

| Command | Effect |
|---|---|
| `row <track> <16 steps>` | Writes a track, `x` for a hit and `.` for a rest |
| `accents <16 steps>` | Writes the total accents |
| `hit <track>` | Plays one hit |
| `knob <section> <knob> <0..1>` | Turns a voice knob |
| `total <0..1>`, `volume <0..1>` | Turns TOTAL ACCENT or VOLUME |
| `tempo <37..290>` | Sets the tempo in BPM |
| `shuffle <1..7>` | Sets the shuffle of the selected pattern |
| `tempo-mode int`, `midi` or `din` | Chooses the clock |
| `start`, `stop` | Controls playback |

Tracks are `BD`, `SD`, `LT`, `MT`, `HT`, `RS`, `CP`, `CH`, `OH`, `CR` and `RD`. Sections are numbered from 0 in this
order: bass drum, snare drum, low tom, mid tom, high tom, rim shot, hand clap, hi-hat, crash, ride. Knobs are
numbered from 0 within a section: `knob 0 3 0.8` sets the bass drum's DECAY.
