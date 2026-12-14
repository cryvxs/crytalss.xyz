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
deployment → Source** to **GitHub Actions**.

The message form continues to use the existing Cloudflare Worker endpoint.

## Listening status

The listening widget reads the public ListenBrainz API for `cry_tals` directly,
refreshing every 10 seconds. It keeps linking to the existing Last.fm profile;
only the listening data source changes.

To scrobble Spotify on Windows, install
[Fluent Scrobbler](https://github.com/snw-mint/fluent-scrobbler), open its
**Account** tab, and connect ListenBrainz using your user token from
<https://listenbrainz.org/settings/>. The app supports Spotify desktop and
Spotify Web Player. The token stays in the scrobbler and is not needed by this
website. The widget updates after ListenBrainz receives the player's
now-playing submission and the next page refresh poll.

## Global page views

The page view count is stored by the Cloudflare Worker in a SQLite-backed
Durable Object. After changing `worker/index.js` or `wrangler.toml`, deploy the
updated worker from the repository root with `npx wrangler@latest deploy`
(requires Node.js and npm). It stores only the total count, not visitor IP
addresses.
