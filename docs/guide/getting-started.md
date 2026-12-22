# Getting started

The app is developed on macOS, and there are no prebuilt binaries: you build it with a recent stable
[Rust toolchain](https://rustup.rs).

## Run the app

```bash
git clone https://github.com/polem/nine-oh-nine.git
cd nine-oh-nine
cargo run --release -p tr909_app --bin tr909
```

Use `--release`: the circuits are simulated in real time.

![The app at launch: the display reads 138 BPM and the first PATTERN PLAY key is lit.](./images/at-launch.webp)

The machine starts with a techno pattern playing. Drag a knob up or down to change the sound, and use
**START** and **STOP/CONT** to control playback. To write your own pattern, see
[Front panel](./front-panel#write-a-pattern).

## Add the hi-hat and cymbal ROMs

The original plays its hi-hats, crash and ride from sample ROMs. They are not distributed here. If you have dumps
from your own machine, put them in `~/.tr909/roms`:

| File | Chip on the board |
|---|---|
| `hihat.bin` | C43 |
| `crash.bin` | C42 |
| `ride.bin` | C44 |

Without them, those voices use a synthetic stand-in and sound noticeably different. Every other voice is unaffected.

## Where your patterns are saved

The app saves patterns and tracks to `~/.tr909/memory.bin` after each change. Set `TR909_MEMORY` to use another
file. Two running copies share the same file, and each can overwrite the other's changes.

The [plugin](../plugin) saves its patterns in the host project instead.
