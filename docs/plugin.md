# Plugin

CLAP, VST3 and AUv2 instrument of the whole machine (`plugin/`).

[Install it](./guide/getting-started#install) from a release, or build it.

## Build

```
cargo xtask bundle [--install]
```

`PLUGIN_DEPS` (default `~/.tr909/plugin-deps`) holds clones of `free-audio/clap-wrapper`, `free-audio/clap` and `apple/AudioUnitSDK` at tag
`AudioUnitSDK-1.1.0` (newer tags need C++23 and break clap-wrapper's build). Bundles land in `target/bundled`;
`--install` copies them to `~/Library/Audio/Plug-Ins/{CLAP,VST3,Components}` and restarts
`AudioComponentRegistrar`. `cargo xtask package` zips the plugins with the app for a release, and needs
`cargo install cargo-bundle-licenses`. The `.component` is clap-wrapper's AUv2 shell with the `.clap` embedded.

IDs: CLAP `org.tr909-emulation.tr909`, VST3 class `Tr909EmuMachine1`, AU `aumu T909 Tr9e`.

## Behaviour

- MIDI notes on any channel, 909 key map; velocity sets the accent latch as `Machine::midi` does. Note-off is
  ignored. Hits go out on the next scan interrupt, up to 1.92 ms later, as on the machine.
- Outputs: stereo Mix (the mono mix on both sides, after VOLUME), then BD, SD, LT, MT, HT, RS, CP, HH, CR, RD
  individual outputs, before VOLUME. Every voice always stays in the mix. The individual outputs carry the mono
  jack on both channels: mono buses make clap-wrapper's AUv2 offer mono on the main bus, which fails auval.
- Parameters: every panel knob (`<section>_<knob>` ids, e.g. `snare_drum_snappy`), TOTAL ACCENT and VOLUME.
  Only VOLUME is smoothed; knobs reach the circuits at most 64 samples apart. TOTAL ACCENT scales accented
  sequencer steps only, so it does nothing to MIDI hits.
- ROMs come from `$TR909_ROMS` or `~/.tr909/roms` when the plugin is activated, else the stand-ins.
- Editor: the app's front panel (`panel/`), at a fixed 1200×750. Knobs drive the parameters; keys drive the
  machine's own sequencer.
- The patterns, tracks, tempo, tempo mode and selection are saved in the host project with the parameters.

## Follow the host

A new instance follows the host's tempo, position, loop and play/stop. SHIFT + TEMPO MODE switches between
following the host and the internal clock, started by START at the panel's TEMPO. Projects saved before this
existed stay on the internal clock.

- The step comes from the song position: patterns repeat from the start of the song, so starting halfway through a
  bar starts halfway through the pattern.
- A track plays its measures from the start of the song, then is silent, unless CYCLE is on.
- A new selection takes over at the end of the current pattern.
- START, STOP/CONT, the TEMPO knob and measure numbers in track play do nothing. MIDI notes still play, on top of the pattern.
- Steps can only be edited while the host plays, as on the running machine.
- Hits keep the machine's scan delay, up to 3.84 ms ([timing](./timing)), so they don't sit exactly on the host's grid.
