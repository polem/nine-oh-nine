import DefaultTheme from 'vitepress/theme'
import { withBase, type Theme } from 'vitepress'
import { h } from 'vue'
import './style.css'

export default {
  extends: DefaultTheme,
  Layout: () =>
    h(DefaultTheme.Layout, null, {
      'home-hero-after': () =>
        h('div', { class: 'panel-shot' }, [
          h('img', {
            src: withBase('/panel.webp'),
            width: 1440,
            height: 900,
            alt: 'The front panel: knobs for each voice, the red tempo display, and sixteen step keys along the bottom.',
          }),
        ]),
    }),
} satisfies Theme
