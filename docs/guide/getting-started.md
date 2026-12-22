# Getting started

You need a Mac with Apple Silicon.

## Install

1. Download the zip from the [latest release](https://github.com/polem/nine-oh-nine/releases/latest) and open it.
2. The files are not notarized by Apple, so macOS blocks them. Clear the quarantine in Terminal, before moving
   anything out of the folder:

   ```bash
   xattr -dr com.apple.quarantine ~/Downloads/nine-oh-nine
   ```

3. Move **nine-oh-nine.app** to your Applications folder.
4. To use it in a DAW, move the format it takes to its folder, then restart the DAW:

   | File | Folder |
   |---|---|
   | `nine-oh-nine.component` (GarageBand, Logic) | `~/Library/Audio/Plug-Ins/Components` |
   | `nine-oh-nine.vst3` | `~/Library/Audio/Plug-Ins/VST3` |
   | `nine-oh-nine.clap` | `~/Library/Audio/Plug-Ins/CLAP` |

   In Finder, **Go › Go to Folder…** opens them; create the folder if it doesn't exist. If your DAW doesn't list the
   plugin, restart the Mac: macOS caches its list of Audio Units.

   If you had version 0.1.0, delete its `TR-909` files there: both versions are the same plugin to a DAW, and your
   projects will open with the new one.

## Build from source

With a recent stable [Rust toolchain](https://rustup.rs):

```bash
git clone https://github.com/polem/nine-oh-nine.git
cd nine-oh-nine
cargo run --release -p tr909_app --bin tr909
```

Use `--release`: the circuits are simulated in real time. The plugins have [their own build](../plugin#build).

## First sounds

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
