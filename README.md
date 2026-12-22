# nine-oh-nine

![The front panel, seen from above](docs/public/panel.webp)

A circuit-level emulation of the 1984 TR-909 drum machine, in Rust. Each voice is modelled from the service
notes' schematics and checked against ngspice netlists (`spice/`); the sequencer follows the v4.0 firmware's
timing, accent and shuffle logic. See `docs/fidelity-audit.md` for what is verified and what is still open.

Documentation: https://polem.github.io/nine-oh-nine/ (sources in `docs/`, `npm run dev` there to preview).

[Install it](https://polem.github.io/nine-oh-nine/guide/getting-started#install) as an app or as a CLAP, VST3 or AU
plugin, on Macs with Apple Silicon.

- `src/`: the voices and the machine.
- `panel/`: the front panel's 3D view and key logic, shared by the app and the plugin.
- `app/`: 3D view of the front panel with the step sequencer, control pipe and MIDI input.
- `plugin/`: CLAP, VST3 and AUv2 instrument (`docs/plugin.md`).

The hi-hat and cymbal voices need dumps of the original sample ROMs in `~/.tr909/roms/{hihat,crash,ride}.bin`.
They are not distributed here.

Not affiliated with or endorsed by Roland. TR-909 is a trademark of Roland Corporation.

## License

MIT (`LICENSE`). Every plugin format is built from one library that links nih-plug's GPLv3 VST3 bindings, so the
plugin binaries are GPLv3.
Fonts: see `panel/assets/fonts/README.md`.
