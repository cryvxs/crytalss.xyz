# crytalss.xyz

The site UI is written in Rust with Yew and compiled to WebAssembly.

## Local development

Install the WebAssembly target and Trunk, then run:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
trunk serve
```

Create the static deployment bundle with `trunk build --release`. Deploy the
generated `dist/` directory as the site root. The status JSON files and the
`Images/`, `css/`, and `fontface/` assets are copied into that bundle.

The message form continues to use the existing Cloudflare Worker endpoint.

## Last.fm status

The listening widget reads `lastfm-status.json`, which the Last.fm status
workflow refreshes every five minutes. Create a key at
<https://www.last.fm/api/account/create>, add it as a `LASTFM_API_KEY`
repository secret under **Settings → Secrets and variables → Actions**, then
run the **Last.fm status update** workflow once. The API key is only used by
the workflow and is not included in the website bundle.

## Global page views

The page view count is stored by the Cloudflare Worker in a SQLite-backed
Durable Object. After changing `worker/index.js` or `wrangler.toml`, deploy the
updated worker from the repository root with `wrangler deploy`. It stores only
the total count, not visitor IP addresses.
