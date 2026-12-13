# crytalss.xyz

The site UI is written in Rust with Yew and compiled to WebAssembly.

## Local development

Install the WebAssembly target and Trunk, then run:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
trunk serve
```

Create the static deployment bundle with `trunk build --release`. The
`Deploy GitHub Pages` workflow builds and deploys the generated `dist/`
directory on pushes to `main`.

For the first deployment, set the repository's **Settings → Pages → Build and
deployment → Source** to **GitHub Actions**. The workflow also runs after
Last.fm status changes so the published status JSON stays current.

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
updated worker from the repository root with `npx wrangler@latest deploy`
(requires Node.js and npm). It stores only the total count, not visitor IP
addresses.
