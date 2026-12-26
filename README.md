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
- **CSS/JS** split per page, small CSS inlined, compressed at build time.
- **Images and video** HEIC, PNG, TIFF and more become WebP at several sizes; video becomes MP4 with ffmpeg.
- **Everything else passes through** APIs, forms, cookies, redirects, WebSocket.

The server is a single program, written in Rust inside, and you never have to know or install Rust.

## Numbers

A shop with 12 products on one page, on a 4-core machine. [How it was measured and what to watch for](bench/README.md)

| | svelte-isr | Next.js 16 | SvelteKit 3 |
|---|---|---|---|
| Largest image on screen (slow mobile) | **1,116 ms** | 1,524 ms | 1,172 ms |
| Button ready | 806 ms | 2,203 ms | **632 ms** |
| JavaScript | **17 KB** | 145 KB | 38 KB |
| Whole page | 327 KB | 453 KB | **266 KB** |
| Requests per second on 1 core | **32,201** | 1,049 | 437 |

SvelteKit has no built-in ISR when it runs on your own server, so it renders every time.

## Know before you use it

- Version 0.1 has not yet run a large production site.
- Run only one `svelte-isr`; the pages it keeps are held in memory. The backend can have as many instances as you like.
- Only pages that look the same to everyone can be kept; the backend does not receive cookies on those pages.
- `await` does not work in components: fetch in the backend and pass the data in.
- Pages navigate with normal full loads, not as a single-page app (SPA).
- A component that loops forever hangs one renderer until the program restarts.

## In this repository

| Folder | |
|---|---|
| `js/` | The parts a Svelte project uses: the commands, `<Image>`, `<Video>` |
| `src/` | The server program and the Rust library it uses |
| `backends/` | The same shop in Go, Python and Rust, with tests |
| `demo/` | An example embedded in Rust: `npm install && npm run build && cargo run --release` |
| `docs/`, `site/` | The documentation and the site built from it: `cd site && npm ci && npm run build` |
| `bench/` | All the measurements |

Test with `cargo test --features server` (needs ffmpeg).

**Making a release:** change the version in both `package.json` and `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and push to `main`. When the tests pass on every system, GitHub makes the tag and release.

## License

[MIT](LICENSE)
