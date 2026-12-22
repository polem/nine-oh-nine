import { defineConfig } from 'vitepress'

const repository = 'https://github.com/polem/nine-oh-nine'

export default defineConfig({
  title: 'nine-oh-nine',
  description: 'A circuit-level emulation of the 1984 TR-909 drum machine, in Rust.',
  lang: 'en',
  base: '/nine-oh-nine/',
  // The logo font is shared with the front panel, outside the docs folder.
  vite: { server: { fs: { allow: ['..'] } } },
  themeConfig: {
    nav: [
      { text: 'Guide', link: '/guide/getting-started', activeMatch: '/guide/' },
      { text: 'How faithful is it?', link: '/fidelity-audit' },
    ],
    sidebar: [
      {
        text: 'Guide',
        items: [
          { text: 'Getting started', link: '/guide/getting-started' },
          { text: 'Front panel', link: '/guide/front-panel' },
          { text: 'MIDI and scripting', link: '/guide/midi-and-scripting' },
          { text: 'Plugin', link: '/plugin' },
        ],
      },
      {
        text: 'Fidelity',
        items: [
          { text: 'Audit', link: '/fidelity-audit' },
          { text: 'Timing and groove', link: '/timing' },
          { text: 'Firmware', link: '/firmware-reading' },
        ],
      },
      {
        text: 'Schematic readings',
        items: [
          { text: 'Bass drum', link: '/bd-reading' },
          { text: 'Snare drum', link: '/snare-reading' },
          { text: 'Toms', link: '/tom-reading' },
          { text: 'Rim shot', link: '/rim-shot-reading' },
          { text: 'Hand clap', link: '/hand-clap-reading' },
          { text: 'Hi-hat, crash, ride', link: '/rom-voices-reading' },
          { text: 'Noise generator', link: '/noise-reading' },
        ],
      },
    ],
    search: { provider: 'local' },
    outline: [2, 3],
    socialLinks: [{ icon: 'github', link: repository }],
    editLink: { pattern: `${repository}/edit/main/docs/:path`, text: 'Edit this page on GitHub' },
    footer: { message: 'MIT licensed. Not affiliated with or endorsed by Roland. TR-909 is a trademark of Roland Corporation.' },
  },
})
