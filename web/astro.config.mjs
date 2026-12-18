import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import mdx from '@astrojs/mdx';

const base = process.env.BASE_PATH ?? '/lugterm';
const site = process.env.SITE_URL ?? 'https://ramon-ariel-et12.github.io';

export default defineConfig({
  site,
  base,
  integrations: [
    starlight({
      title: 'Lugterm',
      description:
        'A keyboard-first terminal multiplexer written in Rust: persistent sessions, real PTY panes, a scriptable CLI, and a modern TUI.',
      logo: { src: './src/assets/logo.svg', alt: 'Lugterm' },
      favicon: '/favicon.svg',
      lastUpdated: true,
      editLink: {
        baseUrl: 'https://github.com/Ramon-Ariel-ET12/lugterm/edit/main/web/',
      },
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/Ramon-Ariel-ET12/lugterm',
        },
      ],
      customCss: ['./src/styles/custom.css'],
      head: [
        { tag: 'meta', attrs: { name: 'theme-color', content: '#090d12' } },
        { tag: 'meta', attrs: { property: 'og:type', content: 'website' } },
      ],
      sidebar: [
        {
          label: 'Introduction',
          items: [
            { label: 'Overview', slug: 'index' },
            { label: 'Concepts', slug: 'introduction/concepts' },
            { label: 'Support & status', slug: 'introduction/status' },
          ],
        },
        {
          label: 'Getting started',
          items: [
            'getting-started/installation',
            'getting-started/first-session',
            'getting-started/navigation',
          ],
        },
        {
          label: 'User guide',
          items: [
            'guide/sessions',
            'guide/windows',
            'guide/panes',
            'guide/layouts',
            'guide/manager',
            'guide/keybindings',
            'guide/copy-mode',
            'guide/status-bar',
            'guide/themes',
            'guide/hooks',
          ],
        },
        {
          label: 'CLI reference',
          items: [
            'cli/overview',
            'cli/sessions',
            'cli/windows-panes',
            'cli/configuration-server',
            'cli/targets-output',
          ],
        },
        {
          label: 'Configuration',
          items: [
            'configuration/file',
            'configuration/reference',
            'configuration/themes',
            'configuration/keybindings',
          ],
        },
        {
          label: 'Advanced',
          items: [
            'advanced/automation',
            'advanced/ipc',
            'advanced/persistence',
            'advanced/activity',
            'advanced/plugins',
          ],
        },
        {
          label: 'Reference',
          items: [
            'reference/shortcuts',
            'reference/compatibility',
            'reference/releases',
          ],
        },
      ],
    }),
    mdx(),
  ],
});
