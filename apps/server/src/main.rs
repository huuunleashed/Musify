//! Musify server.
//!
//! The front door: music, audio, accounts and the admin area are answered
//! here; Listen Together (rooms and their socket) is forwarded to the Express
//! server, with the caller's account attached. The built web app is served
//! from disk with a fallback to `index.html` so client-side routes survive a
//! reload.

mod accounts;
mod artist;
mod browse;
mod cache;
mod charts;
mod config;
mod cors;
mod db;
mod error;
mod extract;
mod identity;
mod import;
mod lyrics;
mod proxy;
mod rate_limit;
mod recommend;
mod routes;
mod search;
mod stream;
mod system;
mod ytmusic;

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderName, HeaderValue, header},
    middleware,
    response::Response,
    routing::{any, delete, get, patch, post, put},
};
use tower_http::{
    compression::CompressionLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::{
    accounts::{Accounts, Settings, mail::Mailer},
    config::Config,
    proxy::LegacyProxy,
    rate_limit::RateLimiter,
    routes::{
        admin::{self, AdminService},
        auth,
        browse::BrowseService,
        charts::ChartsService,
        import::ImportService,
        lyrics::LyricsService,
        me,
        recommend::RecommendService,
        search::SearchService,
    },
    stream::{StreamService, loudness::Loudness, resolver::Resolvers},
    ytmusic::YtMusic,
};

#[derive(Clone)]
pub struct AppState {
    pub proxy: LegacyProxy,
    pub lyrics: Arc<LyricsService>,
    pub charts: Arc<ChartsService>,
    pub browse: Arc<BrowseService>,
    pub search: Arc<SearchService>,
    pub recommend: Arc<RecommendService>,
    pub import: Arc<ImportService>,
    pub stream: Arc<StreamService<Resolvers>>,
    pub loudness: Arc<Loudness>,
    pub admin: Arc<AdminService>,
    pub accounts: Arc<Accounts>,
    pub monitor: system::Monitor,
}

async fn forward_to_legacy(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    mut request: Request,
) -> Response {
    identity::attach(&state.accounts, &mut request).await;
    state.proxy.forward(peer, request).await
}

/// Labels responses this server produced itself, so it is visible from the
/// outside which routes have moved off Express.
async fn mark_native(mut response: Response) -> Response {
    response.headers_mut().insert(
        HeaderName::from_static("x-musify-served-by"),
        HeaderValue::from_static("rust"),
    );
    response
}

/// Headers Express put on every answer; account answers are never cached.
async fn protect(request: Request, next: middleware::Next) -> Response {
    let private = ["/api/auth", "/api/admin", "/api/me"]
        .iter()
        .any(|prefix| request.uri().path().starts_with(prefix));
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    if private {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store, private"),
        );
    }
    response
}

fn build_router(config: &Config) -> Result<Router, Box<dyn std::error::Error>> {
    // One YouTube Music client for every route that needs it.
    let music = Arc::new(YtMusic::new(config.data_dir.join("ytmusic"))?);
    let settings = Settings::from_lookup(|key| std::env::var(key).ok());
    let mailer = Mailer::from_lookup(|key| std::env::var(key).ok())?;
    let accounts = Arc::new(Accounts::open(
        &settings,
        config.trusted_proxies,
        config.cors_origins.clone(),
        mailer,
    )?);
    let disk_paths = vec![
        settings
            .db_path
            .parent()
            .map_or_else(|| config.data_dir.clone(), ToOwned::to_owned),
        config.data_dir.clone(),
    ];
    let state = AppState {
        proxy: LegacyProxy::new(&config.legacy_url),
        lyrics: Arc::new(LyricsService::new()?),
        charts: Arc::new(ChartsService::new(music.clone())),
        browse: Arc::new(BrowseService::new(music.clone())),
        search: Arc::new(SearchService::new(music.clone(), config.search_ttl)),
        recommend: Arc::new(RecommendService::new(music.clone(), config.search_ttl)),
        import: Arc::new(ImportService::new(music.clone())?),
        stream: Arc::new(StreamService::new(
            Arc::new(Resolvers::new(&config.data_dir, |key| {
                std::env::var(key).ok()
            })?),
            &config.data_dir.join("audio"),
            config.audio_cache_bytes,
        )?),
        admin: Arc::new(AdminService::new(config.data_dir.clone())),
        loudness: Arc::new(Loudness::new(accounts.db.clone())),
        accounts,
        monitor: system::Monitor::start(disk_paths),
    };
    let limiter = Arc::new(RateLimiter::express_defaults().trusting(config.trusted_proxies));

    let accounts_routes = Router::new()
        .route("/api/auth/login", post(auth::login))
        .route("/api/admin/login", post(auth::admin_login))
        .route("/api/auth/register-request", post(auth::register))
        .route("/api/auth/restore", post(auth::restore))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/options", get(auth::options))
        .route("/api/auth/forgot-password", post(auth::forgot_password))
        .route("/api/auth/reset-password", post(auth::reset_password))
        .route(
            "/api/me",
            get(me::me).patch(me::update_me).delete(me::delete_me),
        )
        .route("/api/me/password", post(me::change_password))
        .route("/api/me/plays", get(me::my_plays))
        .route(
            "/api/me/sessions",
            get(me::sessions).delete(me::end_other_sessions),
        )
        .route("/api/me/sessions/{id}", delete(me::end_session))
        .route(
            "/api/me/sync/{kind}",
            get(me::get_synced).put(me::put_synced),
        )
        .route(
            "/api/profile/avatar",
            put(me::put_avatar).delete(me::delete_avatar),
        )
        .route("/api/avatars/{id}", get(me::avatar))
        .route("/api/avatars/{id}/meta", get(me::avatar_meta))
        .route("/api/stats/play", post(me::record_play))
        .route("/api/announcements/public", get(me::public_notices))
        .route("/api/announcements/unread", get(me::unread_notices))
        .route("/api/announcements/{id}/read", post(me::read_notice))
        .route("/api/admin/dashboard", get(admin::dashboard))
        .route(
            "/api/admin/users",
            get(admin::users).post(admin::create_user),
        )
        .route(
            "/api/admin/users/{id}",
            patch(admin::update_user).delete(admin::delete_user),
        )
        .route("/api/admin/users/{id}/password", post(admin::set_password))
        .route("/api/admin/requests/{id}/approve", post(admin::approve))
        .route("/api/admin/requests/{id}/reject", post(admin::reject))
        .route(
            "/api/admin/announcements",
            get(admin::announcements).post(admin::create_announcement),
        )
        .route(
            "/api/admin/announcements/{id}",
            patch(admin::update_announcement).delete(admin::delete_announcement),
        )
        .route("/api/admin/conclude/preview", get(admin::conclude_preview))
        .route("/api/admin/conclude/send", post(admin::conclude_send))
        .route("/api/admin/server-health", get(admin::server_health))
        .route("/api/admin/audio", get(admin::audio))
        .route(
            "/api/admin/settings",
            get(admin::settings).patch(admin::update_settings),
        );

    // Routes this server owns. Rate limiting, CORS and compression wrap only
    // these: proxied routes still get all three from Express, and applying
    // them twice would halve the rate budget and duplicate headers.
    let native = Router::new()
        .route("/api/health", get(routes::health::health))
        .route("/api/lyrics", get(routes::lyrics::lyrics))
        .route("/api/charts", get(routes::charts::charts))
        .route("/api/charts/overview", get(routes::browse::charts_overview))
        .route("/api/playlist/{id}", get(routes::browse::playlist))
        .route("/api/album/{id}", get(routes::browse::album))
        .route(
            "/api/search/collections",
            get(routes::browse::search_collections),
        )
        .route("/api/search/suggestions", get(routes::browse::suggestions))
        .route("/api/browse/genres", get(routes::browse::genres))
        .route("/api/browse/genre/{id}", get(routes::browse::genre))
        .route("/api/browse/new", get(routes::browse::new_releases))
        .route("/api/search", get(routes::search::search))
        .route("/api/artist/resolve", get(routes::search::resolve_artist))
        .route("/api/artist/{id}", get(routes::search::artist))
        .route(
            "/api/recommendations",
            get(routes::recommend::recommendations),
        )
        .route(
            "/api/recommendations/personalized",
            get(routes::recommend::personalized).post(routes::recommend::personalized_post),
        )
        .route("/api/resolve/{id}", get(routes::stream::resolve))
        .route("/api/loudness/{id}", get(routes::stream::loudness))
        .route("/api/import/resolve", post(routes::import::resolve))
        .merge(accounts_routes)
        .layer(middleware::from_fn(protect))
        .layer(middleware::from_fn_with_state(limiter, rate_limit::enforce))
        .layer(middleware::map_response(mark_native))
        .layer(CompressionLayer::new())
        .layer(cors::layer(config.cors_origins.clone()));

    // Audio is kept apart from the routes above: compressing it would break
    // `Range`, and a listener scrubbing through a track must not run into the
    // request limit (the old server exempted it too).
    let media = Router::new()
        .route("/api/stream/{id}", get(routes::stream::stream))
        .layer(middleware::map_response(mark_native))
        .layer(cors::layer(config.cors_origins.clone()));

    let web_app = ServeDir::new(&config.web_dist)
        .fallback(ServeFile::new(config.web_dist.join("index.html")));

    Ok(Router::new()
        .merge(native)
        .merge(media)
        .route("/api/{*rest}", any(forward_to_legacy))
        .route("/ws/{*rest}", any(forward_to_legacy))
        .with_state(state)
        // Static assets compress well; proxied responses never reach this layer.
        .fallback_service(
            tower::ServiceBuilder::new()
                .layer(CompressionLayer::new())
                .service(web_app),
        )
        // The path only: room sockets carry the session token in their query string,
        // and that must not end up in a log file.
        .layer(TraceLayer::new_for_http().make_span_with(|request: &Request| {
            tracing::debug_span!("request", method = %request.method(), path = request.uri().path())
        })))
}

async fn shutdown_signal() {
    // If the handler cannot be installed the server simply runs until killed.
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The working directory's `.env`, then this crate's (for `npm run dev:server`
    // from the repository root). Neither overrides a variable already set.
    dotenvy::dotenv().ok();
    dotenvy::from_path(concat!(env!("CARGO_MANIFEST_DIR"), "/.env")).ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "musify_server=info,tower_http=warn".into()),
        )
        .init();

    let config = Config::from_env()?;
    let app = build_router(&config)?;
    let listener = tokio::net::TcpListener::bind(config.listen).await?;

    tracing::info!(
        listen = %config.listen,
        legacy = %config.legacy_url,
        web = %config.web_dist.display(),
        "musify server ready"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}
