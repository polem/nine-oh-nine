# TR-909 plugin

CLAP, VST3 and AUv2 instrument of the whole machine (`plugin/`).

## Build

```
cargo xtask bundle [--install]
```

`PLUGIN_DEPS` (default `~/.tr909/plugin-deps`) holds clones of `free-audio/clap-wrapper`, `free-audio/clap` and `apple/AudioUnitSDK` at tag
`AudioUnitSDK-1.1.0` (newer tags need C++23 and break clap-wrapper's build). Bundles land in `target/bundled`;
`--install` copies them to `~/Library/Audio/Plug-Ins/{CLAP,VST3,Components}` and restarts
`AudioComponentRegistrar`. The `.component` is clap-wrapper's AUv2 shell with the `.clap` embedded.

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
  machine's own sequencer, which runs at the panel's TEMPO.
- The patterns, tracks, tempo and selection are saved in the host project with the parameters.

Not yet: the step sequencer synced to host transport.
