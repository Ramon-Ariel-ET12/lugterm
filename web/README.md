# Lugterm documentation website

Public documentation and release notes for Lugterm, built with Astro, Starlight, and Bun.

## Requirements

- Bun 1.4.5 (see `package.json`; CI installs the same pinned version)
- Node.js is not required for normal commands; Bun runs the tooling.

## Develop

```sh
cd web
bun install --frozen-lockfile
bun run dev        # http://localhost:4321/lugterm/
```

The site deploys to `https://ramon-ariel-et12.github.io/lugterm/`, so the base
path is `/lugterm` by default. Override with `BASE_PATH=/` for a root preview.

## Checks and production build

```sh
bun run check      # Astro + TypeScript diagnostics
bun run build      # static output in dist/
bun run verify     # validates required files and internal links/assets
bun run preview    # serve dist/ via Astro preview
```

## Deploy

`.github/workflows/pages.yml` builds `web/` on pushes to `main` and uploads the
generated `dist/` artifact to GitHub Pages. It uses the official Pages Actions
and requires Pages to be configured with **Source: GitHub Actions**.

## Content policy

- Public pages describe behavior that is implemented in the current source
  tree. Planned or unavailable features are explicitly marked.
- Internal Rust engineering documentation lives in [`../docs/`](../docs/), not
  here.
- The project status matrix is maintained in
  [`../docs/status.md`](../docs/status.md); public pages link to it instead of
  keeping a competing checklist.
