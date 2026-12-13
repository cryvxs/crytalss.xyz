use gloo_net::http::Request;
use gloo_timers::callback::{Interval, Timeout};
use serde::Deserialize;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlInputElement, SubmitEvent};
use yew::prelude::*;

const MESSAGE_ENDPOINT: &str = "https://crytalss-message-relay.noahkaminskyg.workers.dev";
const LASTFM_PROFILE_URL: &str = "https://www.last.fm/user/crystalvxs";
const PAGE_VIEWS_ENDPOINT: &str = "https://crytalss-message-relay.noahkaminskyg.workers.dev/views";

#[derive(Clone, Debug, Deserialize)]
struct ListenBrainzData {
    updated_at: Option<String>,
    now_playing: Option<bool>,
    track: Option<ListenBrainzTrack>,
}

#[derive(Clone, Debug, Deserialize)]
struct ListenBrainzTrack {
    name: Option<String>,
    artists: Option<String>,
    artwork_url: Option<String>,
    played_at: Option<String>,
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

fn track_time_ago(played_at: Option<&str>) -> Option<String> {
    let milliseconds = js_sys::Date::parse(played_at?);
    if !milliseconds.is_finite() || milliseconds < 0.0 {
        return None;
    }
    time_ago(Some((milliseconds / 1000.0) as i64))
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
    let easter_egg = use_state(|| false);
    let man_visible = use_state(|| 0u8);
    let tree_clicks = use_state(|| 0u8);
    let tree_click_cooldown = use_state(|| false);

    {
        let listening = listening.clone();
        let steam = steam.clone();
        use_effect_with((), move |_| {
            let listening_initial = listening.clone();
            spawn_local(async move {
                listening_initial.set(match fetch_status("/listenbrainz-status.json").await {
                    Ok(data) => LoadState::Loaded(data),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("ListenBrainz status fetch failed: {error}").into(),
                        );
                        LoadState::Failed
                    }
                });
            });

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
            let listening_interval = Interval::new(30_000, move || {
                let listening = listening_refresh.clone();
                spawn_local(async move {
                    listening.set(match fetch_status("/listenbrainz-status.json").await {
                        Ok(data) => LoadState::Loaded(data),
                        Err(error) => {
                            web_sys::console::error_1(
                                &format!("ListenBrainz status fetch failed: {error}").into(),
                            );
                            LoadState::Failed
                        }
                    });
                });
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
                match Request::get(PAGE_VIEWS_ENDPOINT).send().await {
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
        let easter_egg = easter_egg.clone();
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
                let already_viewed = document
                    .dyn_ref::<web_sys::HtmlDocument>()
                    .and_then(|document| document.cookie().ok())
                    .unwrap_or_default()
                    .contains("easterEggViewed=");
                if !already_viewed && js_sys::Math::random() < 1.0 / 50.0 {
                    easter_egg.set(true);
                }
            }
            || ()
        });
    }

    {
        let easter_egg = *easter_egg;
        use_effect_with(easter_egg, move |enabled| {
            if let Some(body) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.body())
            {
                if *enabled {
                    body.set_class_name("easter-egg");
                } else {
                    body.set_class_name("");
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

    let on_tree_click = {
        let tree_clicks = tree_clicks.clone();
        let man_visible = man_visible.clone();
        let tree_click_cooldown = tree_click_cooldown.clone();
        Callback::from(move |_| {
            if *tree_click_cooldown || *tree_clicks >= 3 {
                return;
            }
            tree_click_cooldown.set(true);
            let clicks = *tree_clicks + 1;
            tree_clicks.set(clicks);
            let man = clicks.min(3);
            man_visible.set(man);
            if man < 3 {
                let man_visible = man_visible.clone();
                Timeout::new(2_000, move || man_visible.set(0)).forget();
            } else if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                if let Some(document) = document.dyn_ref::<web_sys::HtmlDocument>() {
                    let _ = document.set_cookie("easterEggViewed=true; max-age=315360000; path=/");
                }
            }
            let cooldown = tree_click_cooldown.clone();
            Timeout::new(1_500, move || cooldown.set(false)).forget();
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
            Some(track) if track.name.as_deref().is_some_and(|name| !name.is_empty()) => {
                let status = if data.now_playing.unwrap_or(false) {
                    "Now Playing".into()
                } else if let Some(ago) = track_time_ago(track.played_at.as_deref()) {
                    format!("Last played {ago}")
                } else {
                    "Last Played".into()
                };
                (
                    status,
                    track.name.clone().unwrap_or_default(),
                    track
                        .artists
                        .clone()
                        .unwrap_or_else(|| "unknown artist".into()),
                    track.artwork_url.clone(),
                )
            }
            _ if data.updated_at.is_none() => (
                "ListenBrainz not configured".into(),
                "waiting for the first update".into(),
                String::new(),
                None,
            ),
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
                </div>
            </section>

            <main class="dashboard-grid">
                <section class="dashboard-card intro-card">
                    <div class="card-mark">{"info"}</div>
                    <div class="intro-content">
                        <div class="intro-copy">
                            <h1>{"i'm cry"} <img id="profileEmoji" class="profile-emoji" src={(*emoji).clone()} alt="" /></h1>
                            <ul><li>{"i like playing games"}</li></ul>
                        </div>
                    </div>
                </section>

                <section class="dashboard-card listening-card">
                    <div class="card-mark">{"music"}</div>
                    <div class="card-header"><h2>{"what i'm listening to"}</h2></div>
                    <div class="feature-widget lastfm-widget">
                        <img id="lastfmArtwork" class="lastfm-artwork live-artwork"
                            src={listening_artwork.clone().unwrap_or_else(|| "Images/lastfm.png".into())}
                            style={if listening_artwork.is_some() { "display: block" } else { "display: none" }}
                            alt="Album artwork" />
                        <div class="lastfm-info">
                            <div class="lastfm-status" id="lastfmStatus">{listening_status}</div>
                            <div class="lastfm-track" id="lastfmTrack">{listening_track}</div>
                            <div class="lastfm-artist" id="lastfmArtist">{listening_artist}</div>
                        </div>
                        <a class="lastfm-link" id="lastfmLink" href={LASTFM_PROFILE_URL} target="_blank"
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
                </section>

                <section class="dashboard-card playing-card">
                    <div class="card-mark">{"games"}</div>
                    <div class="card-header"><h2>{"what i'm playing"}</h2></div>
                    <div class="feature-widget steam-widget">
                        <img id="steamArtwork" class="steam-artwork live-artwork"
                            src={steam_artwork.clone().unwrap_or_else(|| "Images/steam.webp".into())}
                            style={if steam_artwork.is_some() { "display: block" } else { "display: none" }}
                            alt="Steam artwork" />
                        <div class="steam-info">
                            <div class="steam-status" id="steamStatus">{steam_status}</div>
                            <div class="steam-game" id="steamGame">{steam_game}</div>
                            <div class="steam-detail" id="steamDetail">{steam_detail}</div>
                        </div>
                        <a class="steam-link" id="steamLink" href={steam_href} target="_blank"
                            rel="noreferrer noopener" title="Steam" aria-label="Steam">
                            <img src="Images/steam.webp" alt="Steam" />
                        </a>
                    </div>
                    <div class="recent-games">
                        <div class="favorite-games" id="recentGames">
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
                <form id="messageForm" class="message-form" onsubmit={on_message_submit}>
                    <input id="messageText" name="message" type="text" maxlength="1983"
                        placeholder="Want to say something?" aria-label="Your message" autocomplete="off"
                        value={(*message).clone()} oninput={on_message_input} ref={message_input_ref} />
                    <input class="message-honeypot" name="website" type="text" tabindex="-1"
                        autocomplete="off" aria-hidden="true" ref={honeypot_ref} />
                    <button type="submit" disabled={*sending}>{"send"}</button>
                </form>
                <p id="messageFormStatus" class="message-form-status" role="status" aria-live="polite">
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

            if *easter_egg {
                <>
                    <img id="easter-egg-tree" src="Images/tree.webp" alt="Tree"
                        style="display: block" onclick={on_tree_click.clone()} />
                    <img id="easter-egg-man" src="Images/man.png" alt="Man"
                        style={if *man_visible == 1 { "display: block" } else { "display: none" }} />
                    <img id="easter-egg-man2" src="Images/man2.png" alt="Man2"
                        style={if *man_visible == 2 { "display: block" } else { "display: none" }} />
                    <img id="easter-egg-man3" src="Images/man3.png" alt="Man3"
                        style={if *man_visible == 3 { "display: block" } else { "display: none" }} />
                </>
            }
        </>
    }
}

fn main() {
    yew::Renderer::<App>::new().render();
}
