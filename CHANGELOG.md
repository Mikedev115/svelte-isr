# Changelog

## Unreleased

- **AVIF for photos.** They show as WebP at once, as before, and get AVIF files in the background: about 40% smaller at the same quality. Browsers that cannot read AVIF still get WebP. Photos that are already stored get theirs when a page shows them. Logos, screenshots and animations stay WebP.
- `<Image>` now puts a photo in a `<picture>`. It has no box of its own, but a style such as `a > img` has to become `a img`.
- Making AVIF takes about half a minute of one processor core for each large photo, and up to 230 MB of memory at that time. In Rust, `config.avif = false` turns it off.

## 0.2.1

- `svelte-isr dev` and `svelte-isr build` say when there is a newer version, and how to get it. They ask GitHub once a day in each project, send nothing about you, and never install anything. They do not ask in CI or without a terminal, and `svelte-isr start` never does. `NO_UPDATE_NOTIFIER=1` turns it off.

## 0.2.0

### Faster long pages

- **Islands.** A page with `export const islands = true` sends scripts only for what it imports with `?island`, or with `?island=visible` when it comes near the screen. The rest is plain HTML, and its data is no longer sent a second time as JSON.
- **`<Long>`** lets the browser lay out long content only where the visitor is.
- Styles of components were in each page twice. Now they are there once.
- The script of a page no longer delays `DOMContentLoaded`.
- A kept page that people come back to is compressed harder, in the background. One that did not change is not compressed again.

### A server that keeps going

- A page that never finishes rendering is stopped after 10 seconds (`RENDER_TIMEOUT`), and one that needs more than 512 MB at once. Before, as many of those as there are CPU cores stopped all rendering until a restart.
- Kept pages take less memory: only the compressed forms are kept.
- Answers such as 404 are kept apart, so requests for nonsense can no longer push out real pages or fill the memory.
- One JavaScript engine starts instead of one per core. Others start when there is work, and stop again. `ENGINES` limits them.
- `cacheDir` keeps a copy of the pages on disk, for a restart while the backend is down.
- `/a%62c` and `/abc` are one page, also when it expires.

### Correct on the server

- `toLocaleString`, `Intl.NumberFormat`, `Intl.DateTimeFormat` and `Intl.PluralRules` give what browsers give. Before, `(1234.5).toLocaleString('th-TH', { style: 'currency', currency: 'THB' })` was `1234.5`.
- `URL`, `URLSearchParams`, `TextEncoder`, `TextDecoder`, `structuredClone`, `atob`, `btoa` and timers are there. Timers never run, because the page is sent before that.
- `Content-Language: th` from the backend becomes `<html lang="th">` of that page.
- Files from `public/` are no longer cached for a year when they are in `public/assets/`, and browsers ask whether the others changed.
- Files from `public/` are no longer copied into `dist/server`.

### Installing

- `@sveltejs/vite-plugin-svelte` 7.1.4 and later is enough.
- Install from the link in [docs/1-start.md](docs/1-start.md). With `github:`, npm writes `git+ssh` into the lockfile, which fails where there is no SSH key.

### To know when upgrading

- Build again: the server program and `dist` belong together.
- `Intl.RelativeTimeFormat`, `Intl.ListFormat`, `Intl.DisplayNames` and `Intl.DurationFormat` now fail with an explanation. Before, they gave wrong text.
- In Rust, `Served::page` is an `isr::Kept`, and its body is `page.body()`.
