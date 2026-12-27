# svelte-isr

The front end is Svelte, the backend can be in any language. `svelte-isr` renders the pages, does ISR (keeps a page to serve, then rebuilds it in the background), and converts images and video. Your backend only has to answer with JSON.

*The documentation is in Thai.*

**[Get started](docs/1-start.md)** · [Svelte in 10 minutes](docs/2-svelte.md) · [Pages](docs/3-pages.md) · [ISR](docs/4-isr.md) · [Images and video](docs/5-media.md) · [Deploying](docs/6-deploy.md) · [All options](docs/7-reference.md) · [Troubleshooting](docs/8-help.md) · [Embedding in Rust](docs/9-rust.md)

## The backend says only this

```http
HTTP/1.1 200 OK
Content-Type: application/json
X-Svelte-Page: Home
X-Isr-Tags: products

{ "products": [{ "id": 1, "name": "Coffee", "price": 60 }] }
```

No library to install in the backend. [The same shop in Go, Python and Rust](backends/) shares one set of pages and passes one set of tests.

```svelte
<script>
	let { products } = $props();
</script>

{#each products as product (product.id)}
	<p>{product.name} {product.price} baht</p>
{/each}
```

When the data changes, answer `X-Isr-Expire: products` and every page that uses products is fresh at once.

## What you get

- **`svelte-isr dev`** saves a file and the page changes at once.
- **ISR** a hundred people arrive at once, the backend is asked once, and the page still opens when the backend is down.
- **Long pages stay fast** mark the parts people click with `?island`: the browser gets scripts for those only, each works as soon as it is there, and `<Long>` lays out what is near the screen.
- **CSS/JS** split per page, small CSS inlined, compressed at build time.
- **Images and video** HEIC, PNG, TIFF and more become WebP and AVIF at several sizes; video becomes MP4 with ffmpeg. It happens on the server, in a queue with limits, so uploads that arrive together do not use up the memory. [Use all of it, a part, or none](#images-and-video-as-much-as-you-want).
- **Everything else passes through** APIs, forms, cookies, redirects, WebSocket.
- **Money and dates** in the visitor's language with `toLocaleString`, and `<html lang>` for each page.
- **New versions** `dev` and `build` say when there is one, and how to update. [What changed](CHANGELOG.md)

The server is a single program, written in Rust inside, and you never have to know or install Rust.

## Images and video, as much as you want

It is off until you name a folder. Without it nothing is converted, and ffmpeg is not needed.

```js
// vite.config.js
export default svelteIsr({ media: 'media', mediaOff: ['video'] });
```

| You want | Write |
|---|---|
| None of it | leave `media` out |
| All of it | `media: 'media'` |
| Images only | `mediaOff: ['video']` |
| Less work in the background | `mediaOff: ['avif', 'av1']` |

On the server, without a new build:

| Variable | Default | |
|---|---|---|
| `MEDIA_OFF` | from `vite.config.js` | what to leave out, such as `video,av1` |
| `MEDIA_JOBS` | 2, or 1 with fewer than 4 cores | images converted at once |
| `MEDIA_WAIT` | 30 | seconds an upload waits for its turn before it gets a 503 |

Converting happens on the server, because anyone can send a file without going through your page. The visitor waits for the WebP files, or for the poster of a video; AVIF, H.264 and AV1 are made afterwards, one photo and one video at a time. [A form that shows the picture and the progress at once](docs/5-media.md)

20 clips in 4K HDR sent at the same time, on 4 cores with 2 GB of memory, two runs each, with clips made by ffmpeg:

| | 0.3.0 | before |
|---|---|---|
| Accepted | **17 and 17** | 0 and 4 |
| Told to send it again (503) | 3 and 3 | – |
| ffmpeg killed for lack of memory | **0** | 7 and 16 times |

## Numbers

A shop with 12 products on one page, in a Linux container with 4 cores on a busy computer, median of 7 rounds. [How it was measured and what to watch for](bench/README.md)

| | svelte-isr 0.2.1 | Next.js 16 | SvelteKit 3 |
|---|---|---|---|
| Largest image on screen (slow mobile) | 1,324 ms | 1,776 ms | **1,252 ms** |
| Button ready | 826 ms | 2,504 ms | **770 ms** |
| JavaScript | **17 KB** | 145 KB | 38 KB |
| Whole page | 327 KB | 453 KB | **266 KB** |
| Memory after the load | **27 MB** | 256 MB | 232 MB |
| Requests per second on 1 core, roughly | **12,000** | 400 | 410 |

In that table SvelteKit shows its images first, because it had AVIF and 0.2.1 did not. Since 0.3 photos get AVIF here too, also the ones that visitors upload, and **svelte-isr shows them first, in all 12 of 12 rounds**:

| | svelte-isr with AVIF | svelte-isr 0.2.1 | SvelteKit 3 |
|---|---|---|---|
| Largest image on screen (slow mobile) | **924 ms** | 1,228 ms | 1,256 ms |
| Whole page | **220 KB** | 327 KB | 266 KB |

Median of 12 rounds that took turns, after the AVIF files were made; until then a photo is WebP, as in 0.2.1. The button was ready at about the same time as in 0.2.1. Next.js and the rows about load were not measured again. [Details](bench/README.md)

SvelteKit has no built-in ISR when it runs on your own server, so it renders every time.

The requests per second are only a rough figure: other work took the processor, and svelte-isr went from 8,300 to 26,600 between rounds. It was ahead of the other two in all 7.

The same documentation as one long page of 900 sections, on a busy Windows desktop, median of 7 rounds:

| | svelte-isr 0.2 | Next.js 16 | SvelteKit 3 |
|---|---|---|---|
| Text on screen (slow mobile) | **420 ms** | 1,216 ms | 1,816 ms |
| Button ready | **1,485 ms** | 5,672 ms | 4,447 ms |
| Button ready, when the others get `content-visibility` by hand | **1,485 ms** | 4,534 ms | 2,595 ms |
| Whole page | **181 KB** | 557 KB | 243 KB |
| JavaScript memory | **1.9 MB** | 8.9 MB | 22.2 MB |

## Know before you use it

- Version 0.3 has not yet run a large production site.
- Run only one `svelte-isr`; the pages it keeps are held in memory, with an optional copy on disk for restarts (`cacheDir`). The backend can have as many instances as you like.
- Only pages that look the same to everyone can be kept; the backend does not receive cookies on those pages.
- Converting 4K video needs about 2 GB of memory for `svelte-isr` alone; `mediaOff: ['video']` takes images only. An upload that waits more than 30 seconds for its turn gets a 503 and can be sent again. [How the queue works](docs/5-media.md), [how much memory](docs/6-deploy.md)
- Originals are kept, and there is no limit on the total disk space yet.
- `await` does not work in components: fetch in the backend and pass the data in.
- Pages navigate with normal full loads, not as a single-page app (SPA).
- A component that loops forever is stopped after 10 seconds, and that page is a 500. Others are not affected.
- In a page with islands, everything outside them is plain HTML: `onclick` and `$effect` do nothing there.
- On the server, `Intl` covers numbers, dates and plurals. `RelativeTimeFormat` and `ListFormat` do not work there.

## In this repository

| Folder | |
|---|---|
| `js/` | The parts a Svelte project uses: the commands, islands, `<Long>`, `<Image>`, `<Video>` |
| `src/` | The server program and the Rust library it uses |
| `backends/` | The same shop in Go, Python and Rust, with tests |
| `demo/` | An example embedded in Rust: `npm install && npm run build && cargo run --release` |
| `docs/`, `site/` | The documentation and the site built from it: `cd site && npm ci && npm run build` |
| `bench/` | All the measurements |

Test with `cargo test --features server` (needs ffmpeg), `node --test tests/update.js tests/islands.js` (needs Chrome), and `node test.js` in `backends/`.

**Making a release:** change the version in both `package.json` and `Cargo.toml` and in the links in `docs/1-start.md` and `docs/6-deploy.md`, write it down in [CHANGELOG.md](CHANGELOG.md), run `cargo check` to update `Cargo.lock`, and push to `main`. When the tests pass on every system, GitHub makes the tag and release.

## License

[MIT](LICENSE)
