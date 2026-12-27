# Changelog

## Unreleased

- **Buttons in long pages work sooner.** The scripts of islands are now in `<head>`, so an island works while the rest of the page is still on its way. Before, it waited for the end of the page. Pages without `islands = true` did not change.
- **To know when upgrading:** an `?island` may now start before the end of the page is there. One that looks for things outside itself, such as a list of all headings, has to wait for `DOMContentLoaded` first: [how](docs/3-pages.md). Build again: the server program and `dist` belong together.
- **Islands work in `svelte-isr dev` on Linux and macOS.** Their scripts were not found there (a 500 in the console), so nothing in an `?island` reacted. Windows, and `svelte-isr start` on every system, were not affected.

## 0.3.0

- **AVIF for photos.** They show as WebP at once, as before, and get AVIF files in the background: about 40% smaller at the same quality. Browsers that cannot read AVIF still get WebP. Photos that are already stored get theirs when a page shows them. Logos, screenshots and animations stay WebP.
- `<Image>` now puts a photo in a `<picture>`. It has no box of its own, but a style such as `a > img` has to become `a img`.
- Making AVIF takes about half a minute of one processor core for each large photo, and up to 230 MB of memory at that time. `mediaOff: ['avif']` turns it off.

### Leave out what you do not need

- `mediaOff: ['video', 'avif', 'av1']` in `vite.config.js`, or `MEDIA_OFF=video,avif` on the server, turns parts of `media` off. With `video` off, a video gets a 415 and ffmpeg is not started for it; the ones that are stored still play. In Rust it is `config.video`, `config.avif` and `config.av1`. Without `media`, all of it is off, as before.
- A video that waited for its AV1 version still got it after `config.av1 = false` and a restart. Not any more.

### Uploads that arrive together

- **Videos wait for their turn.** Every new video started ffmpeg at once for its poster. Of 20 clips in 4K HDR at the same time, on 4 cores with 2 GB, 0 and 4 were accepted in two runs, and the system killed ffmpeg for lack of memory. Now 17 are accepted in both runs, the others are told to come back, and nothing is killed.
- An upload that waits more than 30 seconds (`MEDIA_WAIT`) gets a **503** with `Retry-After`. **Let your backend pass it on**, and give its request more time than that. In Rust it is the new `media::Error::Busy`, which a `match` on all errors has to name.
- Two images are converted at once, or one with fewer than four cores (`MEDIA_JOBS`). Before it was half of the cores, however little memory there was. An image counts until its work ends, also when the uploader leaves.
- AV1 takes half the memory: 0.9 instead of 1.9 GB for a 4K HDR clip of 6 seconds, in 19 instead of 16 seconds. A poster takes less too, and goes before the conversions in the background.
- An AVIF of 749 bytes could make ffmpeg use 1.2 GB. Files that only ffmpeg reads now have the limit on pixels before they are decoded, as other images did, and get a 413.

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
