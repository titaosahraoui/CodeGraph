# Maintrail website

The one-page site that shows Maintrail and links to the download. It is a static [Astro](https://astro.build) site with its own packages, separate from the app's.

```sh
cd website
pnpm install
pnpm dev      # http://localhost:4321
pnpm build    # type checks, then writes dist/
```

Astro needs Node.js 24. pnpm downloads it for this folder if yours is older.

## What comes from the app

- **The Demo** (`src/demo/`) draws with the app's components in `../src`, in a frame of its own (`/demo/`). The page only loads it where there is room and a mouse; phones get a screenshot.
- **Colours and edge styles** are read from `../src/App.css` and `../src/theme/tokens.ts` when the site is built.

A change to those files can change the site, so CI builds it too.

## Record the Demo again

The Demo replays `src/demo/recording.json`, which the real engine and rust-analyzer produced from the sample project in `../crates/maintrail-core/tests/fixtures/rust_project`. A Rust test fails when the two no longer match. Then run:

```sh
pnpm record-demo
```

## Screenshots

`src/images/` holds each screenshot in both themes. Take them again when the app's interface changes, before a release. `public/og.png` (1200×630) is the preview shown when the site is shared.
