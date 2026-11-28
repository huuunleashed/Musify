//! Musify server.
//!
//! A front door in front of the original Express server: routes implemented
//! here are answered here, everything else under `/api` and `/ws` is forwarded.
//! The built web app is served from disk with a fallback to `index.html` so
//! client-side routes survive a reload.

mod artist;
mod cache;
mod charts;
mod config;
mod cors;
mod import;
mod lyrics;
mod proxy;
mod rate_limit;
mod recommend;
mod routes;
mod search;
mod stream;
mod ytmusic;

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderName, HeaderValue},
    middleware,
    response::Response,
    routing::{any, get, post},
};
use tower_http::{
    compression::CompressionLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::{
    config::Config,
    proxy::LegacyProxy,
    rate_limit::RateLimiter,
    routes::{
        admin::AdminService, charts::ChartsService, import::ImportService, lyrics::LyricsService,
        recommend::RecommendService, search::SearchService,
    },
    stream::{StreamService, resolver::Resolvers},
    ytmusic::YtMusic,
};

#[derive(Clone)]
pub struct AppState {
    pub proxy: LegacyProxy,
    pub lyrics: Arc<LyricsService>,
    pub charts: Arc<ChartsService>,
    pub search: Arc<SearchService>,
    pub recommend: Arc<RecommendService>,
    pub import: Arc<ImportService>,
    pub stream: Arc<StreamService<Resolvers>>,
    pub admin: Arc<AdminService>,
}

async fn forward_to_legacy(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
) -> Response {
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

fn build_router(config: &Config) -> Result<Router, Box<dyn std::error::Error>> {
    // One YouTube Music client for every route that needs it.
    let music = Arc::new(YtMusic::new(config.data_dir.join("ytmusic"))?);
    let state = AppState {
        proxy: LegacyProxy::new(&config.legacy_url),
        lyrics: Arc::new(LyricsService::new()?),
        charts: Arc::new(ChartsService::new(music.clone())),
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
    };
    let limiter = Arc::new(RateLimiter::express_defaults().trusting(config.trusted_proxies));

    // Routes this server owns. Rate limiting, CORS and compression wrap only
    // these: proxied routes still get all three from Express, and applying
    // them twice would halve the rate budget and duplicate headers.
    let native = Router::new()
        .route("/api/health", get(routes::health::health))
        .route("/api/lyrics", get(routes::lyrics::lyrics))
        .route("/api/charts", get(routes::charts::charts))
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
        .route("/api/import/resolve", post(routes::import::resolve))
        .route("/api/admin/audio", get(routes::admin::audio))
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
    dotenvy::dotenv().ok();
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
