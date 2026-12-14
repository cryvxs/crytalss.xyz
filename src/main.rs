use gloo_net::http::Request;
use gloo_timers::callback::Interval;
use serde::Deserialize;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{HtmlInputElement, SubmitEvent};
use yew::prelude::*;

const MESSAGE_ENDPOINT: &str = "https://crytalss-message-relay.noahkaminskyg.workers.dev";
const LASTFM_PROFILE_URL: &str = "https://www.last.fm/user/crystalvxs";
const PAGE_VIEWS_ENDPOINT: &str = "https://crytalss-message-relay.noahkaminskyg.workers.dev/views";
const LISTENBRAINZ_USERNAME: &str = "cry_tals";
const LISTENBRAINZ_POLL_INTERVAL_MS: u32 = 10_000;
const PAGE_VIEW_COOKIE_NAME: &str = "crytalss_page_view_id";
const PAGE_VIEW_COOKIE_MAX_AGE_SECONDS: u32 = 31_536_000;

#[derive(Clone, Debug)]
struct ListenBrainzData {
    now_playing: bool,
    track: Option<ListenBrainzTrack>,
}

#[derive(Clone, Debug)]
struct ListenBrainzTrack {
    name: String,
    artists: String,
    artwork_url: Option<String>,
    played_at: Option<i64>,
}

#[derive(Deserialize)]
struct ListenBrainzApiResponse {
    payload: ListenBrainzApiPayload,
}

#[derive(Deserialize)]
struct ListenBrainzApiPayload {
    #[serde(default)]
    listens: Vec<ListenBrainzApiListen>,
}

#[derive(Deserialize)]
struct ListenBrainzApiListen {
    listened_at: Option<i64>,
    track_metadata: Option<ListenBrainzApiTrackMetadata>,
}

#[derive(Deserialize)]
struct ListenBrainzApiTrackMetadata {
    track_name: Option<String>,
    artist_name: Option<String>,
    mbid_mapping: Option<ListenBrainzMbidMapping>,
}

#[derive(Deserialize)]
struct ListenBrainzMbidMapping {
    caa_release_mbid: Option<String>,
    caa_id: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
struct PageViewCount {
    views: u64,
}

#[derive(Clone, Debug, Deserialize)]
struct SteamData {
    now_playing: Option<bool>,
    current_game: Option<SteamGame>,
    recent_game: Option<SteamGame>,
    recent_games: Option<Vec<SteamGame>>,
    profile_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct SteamGame {
    name: Option<String>,
    appid: Option<u64>,
    last_played_timestamp: Option<i64>,
    img_url: Option<String>,
}

#[derive(Clone, PartialEq)]
enum LoadState<T> {
    Loading,
    Loaded(T),
    Failed,
}

async fn fetch_status<T: for<'de> Deserialize<'de>>(path: &str) -> Result<T, String> {
    let response = Request::get(path)
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    response.json().await.map_err(|error| error.to_string())
}

async fn fetch_listenbrainz_listens(path: &str) -> Result<Vec<ListenBrainzApiListen>, String> {
    let url = format!("https://api.listenbrainz.org/1/user/{LISTENBRAINZ_USERNAME}/{path}");
    let response = Request::get(&url)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    let data: ListenBrainzApiResponse = response.json().await.map_err(|error| error.to_string())?;
    Ok(data.payload.listens)
}

async fn fetch_listenbrainz_status() -> Result<ListenBrainzData, String> {
    let playing = fetch_listenbrainz_listens("playing-now").await?;
    let now_playing = !playing.is_empty();
    let listen = match playing.into_iter().next() {
        Some(listen) => Some(listen),
        None => fetch_listenbrainz_listens("listens?count=1")
            .await?
            .into_iter()
            .next(),
    };

    let track = listen
        .map(|listen| {
            let metadata = listen.track_metadata.ok_or_else(|| {
                "ListenBrainz returned a listen without track metadata".to_string()
            })?;
            let name = metadata
                .track_name
                .filter(|name| !name.trim().is_empty())
                .ok_or_else(|| "ListenBrainz returned a track without a name".to_string())?;
            let artists = metadata
                .artist_name
                .filter(|artist| !artist.trim().is_empty())
                .unwrap_or_else(|| "unknown artist".to_string());
            let artwork_url = metadata.mbid_mapping.and_then(|mapping| {
                let release_mbid = mapping.caa_release_mbid?;
                if !is_valid_mbid(&release_mbid) {
                    return None;
                }
                Some(match mapping.caa_id.filter(|id| *id > 0) {
                    Some(caa_id) => format!(
                        "https://coverartarchive.org/release/{release_mbid}/{caa_id}-250.jpg"
                    ),
                    None => {
                        format!("https://coverartarchive.org/release/{release_mbid}/front-250")
                    }
                })
            });
            Ok::<ListenBrainzTrack, String>(ListenBrainzTrack {
                name,
                artists,
                artwork_url,
                played_at: listen.listened_at,
            })
        })
        .transpose()?;

    Ok(ListenBrainzData { now_playing, track })
}

fn is_valid_mbid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn refresh_listenbrainz_status(listening: UseStateHandle<LoadState<ListenBrainzData>>) {
    spawn_local(async move {
        listening.set(match fetch_listenbrainz_status().await {
            Ok(data) => LoadState::Loaded(data),
            Err(error) => {
                web_sys::console::error_1(
                    &format!("ListenBrainz status fetch failed: {error}").into(),
                );
                LoadState::Failed
            }
        });
    });
}

fn page_view_cookie_value(cookies: &str) -> Option<String> {
    cookies.split(';').find_map(|cookie| {
        let (name, value) = cookie.trim().split_once('=')?;
        (name == PAGE_VIEW_COOKIE_NAME
            && value.len() == 24
            && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
    })
}

fn get_or_create_page_view_cookie() -> Result<String, String> {
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or_else(|| "Browser document is unavailable".to_string())?;
    let document = document
        .dyn_ref::<web_sys::HtmlDocument>()
        .ok_or_else(|| "Browser cookies are unavailable".to_string())?;
    let cookies = document
        .cookie()
        .map_err(|error| format!("Unable to read page-view cookie: {error:?}"))?;
    if let Some(value) = page_view_cookie_value(&cookies) {
        return Ok(value);
    }

    let random = (js_sys::Math::random() * (u32::MAX as f64 + 1.0)) as u32;
    let value = format!("{:016x}{random:08x}", js_sys::Date::now() as u64);
    let cookie = format!(
        "{PAGE_VIEW_COOKIE_NAME}={value}; Max-Age={PAGE_VIEW_COOKIE_MAX_AGE_SECONDS}; Path=/; SameSite=Lax; Secure"
    );
    document
        .set_cookie(&cookie)
        .map_err(|error| format!("Unable to save page-view cookie: {error:?}"))?;

    let cookies = document
        .cookie()
        .map_err(|error| format!("Unable to verify page-view cookie: {error:?}"))?;
    page_view_cookie_value(&cookies)
        .ok_or_else(|| "Browser did not persist the page-view cookie".to_string())
}

fn time_ago(timestamp: Option<i64>) -> Option<String> {
    let seconds = timestamp?;
    let elapsed = (js_sys::Date::now() / 1000.0) as i64 - seconds;
    if elapsed < 60 {
        Some("just now".into())
    } else if elapsed < 3600 {
        Some(format!("{}m ago", elapsed / 60))
    } else if elapsed < 86_400 {
        Some(format!("{}h ago", elapsed / 3600))
    } else if elapsed < 604_800 {
        Some(format!("{}d ago", elapsed / 86_400))
    } else {
        Some(format!("{}w ago", elapsed / 604_800))
    }
}

#[function_component(App)]
fn app() -> Html {
    let listening = use_state(|| LoadState::<ListenBrainzData>::Loading);
    let steam = use_state(|| LoadState::<SteamData>::Loading);
    let page_view_count = use_state(|| None::<u64>);
    let emoji = use_state(|| "Images/emoji.png".to_string());
    let message = use_state(String::new);
    let message_status = use_state(String::new);
    let sending = use_state(|| false);
    let message_input_ref = use_node_ref();
    let honeypot_ref = use_node_ref();
    let luna_audio_ref = use_node_ref();

    let on_luna_click = {
        let luna_audio_ref = luna_audio_ref.clone();
        Callback::from(move |_| {
            let Some(audio) = luna_audio_ref.cast::<web_sys::HtmlAudioElement>() else {
                web_sys::console::error_1(&"Luna audio element is unavailable".into());
                return;
            };
            audio.set_current_time(0.0);
            match audio.play() {
                Ok(play_promise) => {
                    spawn_local(async move {
                        if let Err(error) = JsFuture::from(play_promise).await {
                            web_sys::console::error_1(
                                &format!("Luna audio playback failed: {error:?}").into(),
                            );
                        }
                    });
                }
                Err(error) => web_sys::console::error_1(
                    &format!("Luna audio playback failed: {error:?}").into(),
                ),
            }
        })
    };

    {
        let listening = listening.clone();
        let steam = steam.clone();
        use_effect_with((), move |_| {
            refresh_listenbrainz_status(listening.clone());

            let steam_initial = steam.clone();
            spawn_local(async move {
                steam_initial.set(match fetch_status("/steam-status.json").await {
                    Ok(data) => LoadState::Loaded(data),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("Steam status fetch failed: {error}").into(),
                        );
                        LoadState::Failed
                    }
                });
            });

            let listening_refresh = listening.clone();
            let listening_interval = Interval::new(LISTENBRAINZ_POLL_INTERVAL_MS, move || {
                refresh_listenbrainz_status(listening_refresh.clone());
            });

            let steam_refresh = steam.clone();
            let steam_interval = Interval::new(30_000, move || {
                let steam = steam_refresh.clone();
                spawn_local(async move {
                    steam.set(match fetch_status("/steam-status.json").await {
                        Ok(data) => LoadState::Loaded(data),
                        Err(error) => {
                            web_sys::console::error_1(
                                &format!("Steam status fetch failed: {error}").into(),
                            );
                            LoadState::Failed
                        }
                    });
                });
            });

            || drop((listening_interval, steam_interval))
        });
    }

    {
        let page_view_count = page_view_count.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                let visitor_id = match get_or_create_page_view_cookie() {
                    Ok(visitor_id) => visitor_id,
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("Page view cookie failed: {error}").into(),
                        );
                        return;
                    }
                };
                match Request::get(PAGE_VIEWS_ENDPOINT)
                    .header("X-Page-View-Id", &visitor_id)
                    .send()
                    .await
                {
                    Ok(response) if response.ok() => match response.json::<PageViewCount>().await {
                        Ok(count) => page_view_count.set(Some(count.views)),
                        Err(error) => web_sys::console::error_1(
                            &format!("Page view count response failed: {error}").into(),
                        ),
                    },
                    Ok(response) => web_sys::console::error_1(
                        &format!("Page view count request failed: HTTP {}", response.status())
                            .into(),
                    ),
                    Err(error) => web_sys::console::error_1(
                        &format!("Page view count request failed: {error}").into(),
                    ),
                }
            });
            || ()
        });
    }

    {
        let emoji = emoji.clone();
        use_effect_with((), move |_| {
            let options = [
                "Images/emoji.png",
                "Images/bigsunsmallcloud.png",
                "Images/cloudy.png",
                "Images/rainy.png",
                "Images/snowy.png",
                "Images/stormy.png",
            ];
            let selected = (js_sys::Math::random() * options.len() as f64) as usize;
            emoji.set(options[selected].to_string());
            if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                if let Ok(Some(favicon)) = document.query_selector("link[rel='icon']") {
                    let _ = favicon.set_attribute("href", options[selected]);
                }
            }
            || ()
        });
    }

    let on_message_input = {
        let message = message.clone();
        Callback::from(move |event: InputEvent| {
            let input: HtmlInputElement = event.target_unchecked_into();
            message.set(input.value());
        })
    };

    let on_message_submit = {
        let message = message.clone();
        let message_status = message_status.clone();
        let sending = sending.clone();
        let message_input_ref = message_input_ref.clone();
        let honeypot_ref = honeypot_ref.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            let text = (*message).trim().to_string();
            if text.is_empty() {
                if let Some(input) = message_input_ref.cast::<HtmlInputElement>() {
                    let _ = input.focus();
                }
                return;
            }
            if *sending {
                return;
            }
            let honeypot = honeypot_ref
                .cast::<HtmlInputElement>()
                .map(|input| input.value())
                .unwrap_or_default();
            let message = message.clone();
            let message_status = message_status.clone();
            let sending = sending.clone();
            sending.set(true);
            message_status.set("sending…".into());

            spawn_local(async move {
                let result = async {
                    let payload = serde_json::json!({ "message": text, "website": honeypot });
                    let response = Request::post(MESSAGE_ENDPOINT)
                        .header("Content-Type", "application/json")
                        .body(payload.to_string())
                        .map_err(|error| error.to_string())?
                        .send()
                        .await
                        .map_err(|error| error.to_string())?;
                    if !response.ok() {
                        return Err(format!("HTTP {}", response.status()));
                    }
                    Ok::<(), String>(())
                }
                .await;

                match result {
                    Ok(()) => {
                        message.set(String::new());
                        message_status.set("message sent, thank you!".into());
                    }
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("Message submission failed: {error}").into(),
                        );
                        message_status
                            .set("couldn't send your message. please try again later.".into());
                    }
                }
                sending.set(false);
            });
        })
    };

    let (listening_status, listening_track, listening_artist, listening_artwork) = match &*listening
    {
        LoadState::Loading => (
            "ListenBrainz loading...".to_string(),
            "fetching the latest track…".to_string(),
            String::new(),
            None,
        ),
        LoadState::Failed => (
            "ListenBrainz unavailable".into(),
            "try again later".into(),
            String::new(),
            None,
        ),
        LoadState::Loaded(data) => match &data.track {
            Some(track) if !track.name.is_empty() => {
                let status = if data.now_playing {
                    "Now Playing".into()
                } else if let Some(ago) = time_ago(track.played_at) {
                    format!("Last played {ago}")
                } else {
                    "Last Played".into()
                };
                (
                    status,
                    track.name.clone(),
                    track.artists.clone(),
                    track.artwork_url.clone(),
                )
            }
            _ => (
                "ListenBrainz status".into(),
                "nothing playing yet".into(),
                String::new(),
                None,
            ),
        },
    };

    let (steam_status, steam_game, steam_detail, steam_artwork, steam_href, recent_games) =
        match &*steam {
            LoadState::Loading => (
                "steam loading...".into(),
                "fetching steam data…".into(),
                String::new(),
                None,
                "https://steamcommunity.com/id/cry_tals".into(),
                vec![],
            ),
            LoadState::Failed => (
                "Steam unavailable".into(),
                "unable to load status".into(),
                String::new(),
                None,
                "https://steamcommunity.com/id/cry_tals".into(),
                vec![],
            ),
            LoadState::Loaded(data) => {
                let recent = data
                    .recent_games
                    .clone()
                    .filter(|games| !games.is_empty())
                    .or_else(|| data.recent_game.clone().map(|game| vec![game]))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|game| game.appid.is_some() && game.name.is_some())
                    .take(4)
                    .collect::<Vec<_>>();
                if data.now_playing.unwrap_or(false)
                    && data
                        .current_game
                        .as_ref()
                        .and_then(|game| game.name.as_ref())
                        .is_some()
                {
                    let game = data.current_game.as_ref().unwrap();
                    (
                        "Now Playing".into(),
                        game.name.clone().unwrap_or_default(),
                        "on Steam".into(),
                        game.img_url.clone(),
                        data.profile_url
                            .clone()
                            .unwrap_or_else(|| "https://steamcommunity.com/id/cry_tals".into()),
                        recent,
                    )
                } else if let Some(game) =
                    data.recent_game.as_ref().filter(|game| game.name.is_some())
                {
                    let status = time_ago(game.last_played_timestamp)
                        .map(|ago| format!("Last played {ago}"))
                        .unwrap_or_else(|| "Last Played".into());
                    (
                        status,
                        game.name.clone().unwrap_or_default(),
                        "on Steam".into(),
                        game.img_url.clone(),
                        data.profile_url
                            .clone()
                            .unwrap_or_else(|| "https://steamcommunity.com/id/cry_tals".into()),
                        recent,
                    )
                } else {
                    (
                        "Steam status".into(),
                        "no recent games found".into(),
                        String::new(),
                        None,
                        data.profile_url
                            .clone()
                            .unwrap_or_else(|| "https://steamcommunity.com/id/cry_tals".into()),
                        recent,
                    )
                }
            }
        };

    let social_links = [
        (
            "https://steamcommunity.com/id/cry_tals",
            "Images/steam.webp",
            "Steam",
            "cry_tals",
        ),
        (
            "https://discord.com/users/955250582078238730",
            "Images/discord.webp",
            "Discord",
            "cry_tals",
        ),
        (
            "https://www.tiktok.com/@cry_tals",
            "Images/tiktok.webp",
            "TikTok",
            "cry_tals",
        ),
        (
            "https://www.roblox.com/users/679387671/profile",
            "Images/roblox.webp",
            "Roblox",
            "cry_tals",
        ),
        (
            "https://last.fm/user/crystalvxs",
            "Images/lastfm.png",
            "Last.fm",
            "crystalvxs",
        ),
    ];

    html! {
        <>
            <section class="profile-hero" aria-label="Profile portrait">
                <div class="profile-waves" aria-hidden="true"></div>
                <div class="profile-avatar">
                    <div class="profile-picture-mask">
                        <img class="profile-picture" src="Images/cry.png" alt="Cry profile picture" />
                    </div>
                    <img class="profile-mask" src="Images/circleoverlay.png" alt="" aria-hidden="true" />
                    <img class="profile-ear-popout profile-ear-left" src="Images/cry.png" alt=""
                        aria-hidden="true" />
                    <img class="profile-ear-popout profile-ear-right" src="Images/cry.png" alt=""
                        aria-hidden="true" />
                </div>
            </section>

            <main class="dashboard-grid">
                <section class="dashboard-card intro-card">
                    <div class="card-mark">{"info"}</div>
                    <div class="intro-content">
                        <div class="intro-copy">
                            <h1>{"i'm cry"} <img class="profile-emoji" src={(*emoji).clone()} alt="" /></h1>
                            <ul><li>{"i like playing games"}</li></ul>
                        </div>
                    </div>
                </section>

                <section class="dashboard-card listening-card">
                    <div class="card-mark">{"music"}</div>
                    <div class="card-header"><h2>{"what i'm listening to"}</h2></div>
                    <div class="feature-widget listening-widget">
                        <img class="listening-artwork"
                            src={listening_artwork.clone().unwrap_or_else(|| "Images/lastfm.png".into())}
                            style={if listening_artwork.is_some() { "display: block" } else { "display: none" }}
                            alt="Album artwork" />
                        <div class="listening-info">
                            <div class="listening-status">{listening_status}</div>
                            <div class="listening-track">{listening_track}</div>
                            <div class="listening-artist">{listening_artist}</div>
                        </div>
                        <a class="lastfm-link" href={LASTFM_PROFILE_URL} target="_blank"
                            rel="noreferrer noopener" title="Last.fm" aria-label="Open Last.fm profile">
                            <img src="Images/lastfm.png" alt="" />
                        </a>
                    </div>
                </section>

                <section class="dashboard-card links-card">
                    <div class="card-mark">{"links"}</div>
                    <div class="card-header"><h2>{"where to find me"}</h2></div>
                    <div class="buttons">
                        {for social_links.iter().map(|(href, image, label, username)| html! {
                            <a href={*href} target="_blank" rel="noreferrer noopener">
                                <img src={*image} alt={*label} />
                                <div><div class="linkLabel">{*label}</div><div class="linkSubtext">{*username}</div></div>
                            </a>
                        })}
                    </div>
                    <button class="luna-trigger" type="button" aria-label="Play Luna's meow"
                        onclick={on_luna_click}>
                        <img src="Images/luna.png" alt="" />
                    </button>
                    <audio src="Images/lunameow.mp3" preload="auto"
                        aria-hidden="true" style="display: none" ref={luna_audio_ref} />
                </section>

                <section class="dashboard-card playing-card">
                    <div class="card-mark">{"games"}</div>
                    <div class="card-header"><h2>{"what i'm playing"}</h2></div>
                    <div class="feature-widget steam-widget">
                        <img class="steam-artwork"
                            src={steam_artwork.clone().unwrap_or_else(|| "Images/steam.webp".into())}
                            style={if steam_artwork.is_some() { "display: block" } else { "display: none" }}
                            alt="Steam artwork" />
                        <div class="steam-info">
                            <div class="steam-status">{steam_status}</div>
                            <div class="steam-game">{steam_game}</div>
                            <div class="steam-detail">{steam_detail}</div>
                        </div>
                        <a class="steam-link" href={steam_href} target="_blank"
                            rel="noreferrer noopener" title="Steam" aria-label="Steam">
                            <img src="Images/steam.webp" alt="Steam" />
                        </a>
                    </div>
                    <div class="recent-games">
                        <div class="favorite-games">
                            {for recent_games.iter().map(|game| {
                                let appid = game.appid.unwrap_or_default();
                                let name = game.name.clone().unwrap_or_default();
                                let image = game.img_url.clone().unwrap_or_else(|| format!(
                                    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg"
                                ));
                                html! {
                                    <a class="recent-game-row" href={format!("https://store.steampowered.com/app/{appid}/")}
                                        target="_blank" rel="noreferrer noopener">
                                        <img src={image} alt={format!("{name} artwork")} />
                                    </a>
                                }
                            })}
                        </div>
                    </div>
                </section>
            </main>

            <section class="contact-card" aria-label="Send a message">
                <form class="message-form" onsubmit={on_message_submit}>
                    <input name="message" type="text" maxlength="1983"
                        placeholder="Want to say something?" aria-label="Your message" autocomplete="off"
                        value={(*message).clone()} oninput={on_message_input} ref={message_input_ref} />
                    <input class="message-honeypot" name="website" type="text" tabindex="-1"
                        autocomplete="off" aria-hidden="true" ref={honeypot_ref} />
                    <button type="submit" disabled={*sending}>{"send"}</button>
                </form>
                <p class="message-form-status" role="status" aria-live="polite">
                    {(*message_status).clone()}
                </p>
            </section>

            if let Some(views) = *page_view_count {
                <aside class="page-view-count" aria-label={format!("{views} page views")}>
                    <span>{views}</span>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                        <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12Z" />
                        <circle cx="12" cy="12" r="3" />
                    </svg>
                </aside>
            }

        </>
    }
}

fn main() {
    yew::Renderer::<App>::new().render();
}
