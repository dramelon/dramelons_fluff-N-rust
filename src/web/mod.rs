//! The furred.site web server: one hyper server for every subdomain.
//!
//! - The `Host` header picks a site (see `sites`).
//! - Pages, styles, scripts, and assets are served only when listed in
//!   `www/config/`, and file paths cannot leave `WEB_ROOT`.
//! - `/v<N>/...` paths are versioned JSON APIs (see `api`).
//!
//! Ported from `archived/.../src/furreddotsite/platform/src/main.rs`.

mod api;
mod config;
mod files;
mod html;
mod limits;
mod middleware;
mod navigation;
mod pages;
mod query;
mod response;
mod route_pattern;
mod router;
mod sites;

use std::{convert::Infallible, net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use hyper::{server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::{TcpListener, TcpStream};

use crate::core::{AppError, config::AppConfig, state::SharedState};
use crate::web::{config::WebConfig, limits::ConnectionLimits};

/// Most connections open at once; more are closed at once (see `limits`).
const MAX_CONNECTIONS: usize = 1024;
/// Most connections open at once from one client (one IPv4 address or IPv6
/// /64). Browsers open about six per site.
const MAX_CONNECTIONS_PER_CLIENT: usize = 32;
/// A client must send a request's headers within this time, counted from
/// when the server starts waiting for them; an idle keep-alive connection
/// is closed after it too.
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
/// After this long a connection finishes its current request and closes,
/// so no connection is held forever.
const MAX_CONNECTION_AGE: Duration = Duration::from_secs(5 * 60);
/// How long a connection may take to finish once asked to close.
const CLOSE_GRACE: Duration = Duration::from_secs(10);
/// Read buffer per connection, which also caps a request's headers.
const MAX_BUFFER_BYTES: usize = 64 * 1024;
const MAX_HEADERS: usize = 64;
/// Wait after a failed `accept` (for example, out of file handles) instead of
/// retrying at once in a busy loop.
const ACCEPT_ERROR_PAUSE: Duration = Duration::from_millis(100);

/// Everything a request handler needs, shared by all connections.
pub struct WebState {
    /// Canonical path of `WEB_ROOT`; every served file must be inside it.
    pub root: PathBuf,
    pub data_dir: PathBuf,
    pub config: WebConfig,
    /// State shared with the bot (owner profile and presence).
    pub shared: SharedState,
    pub owner_id: u64,
    /// `LOCAL_ACCESS`: requests from this machine get every access level
    /// (see `middleware::auth`).
    pub local_access: bool,
}

impl WebState {
    fn load(app: &AppConfig, shared: SharedState) -> Result<Self, AppError> {
        let root = app.web_root.canonicalize().map_err(|error| {
            format!(
                "WEB_ROOT '{}' could not be opened: {error}",
                app.web_root.display()
            )
        })?;
        let config = WebConfig::load(&root)?;
        Ok(Self {
            root,
            data_dir: app.data_dir.clone(),
            config,
            shared,
            owner_id: app.owner_id,
            local_access: app.local_access,
        })
    }
}

/// Serves HTTP until the process stops.
pub async fn run(app: &AppConfig, shared: SharedState) -> Result<(), AppError> {
    let state = Arc::new(WebState::load(app, shared)?);
    let listener = TcpListener::bind(app.web_addr).await?;
    println!("Web server listening at http://{}", app.web_addr);
    if state.local_access {
        println!(
            "LOCAL_ACCESS is on: requests from this machine can open every page and make edits."
        );
    }

    let limits = ConnectionLimits::new(MAX_CONNECTIONS, MAX_CONNECTIONS_PER_CLIENT);
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(connection) => connection,
            Err(error) => {
                eprintln!("Failed to accept HTTP connection: {error}");
                tokio::time::sleep(ACCEPT_ERROR_PAUSE).await;
                continue;
            }
        };
        // Over a cap: dropping the stream closes the connection.
        let Some(permit) = limits.try_acquire(peer.ip()) else {
            continue;
        };

        let state = Arc::clone(&state);
        tokio::spawn(async move {
            serve_connection(state, stream, peer).await;
            drop(permit);
        });
    }
}

/// Serves one connection's requests, with the timeouts above.
async fn serve_connection(state: Arc<WebState>, stream: TcpStream, peer: SocketAddr) {
    let service = service_fn(move |request| {
        let state = Arc::clone(&state);
        async move { Ok::<_, Infallible>(router::handle(&state, request, peer).await) }
    });
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_READ_TIMEOUT)
        .max_buf_size(MAX_BUFFER_BYTES)
        .max_headers(MAX_HEADERS);
    let connection = builder.serve_connection(TokioIo::new(stream), service);
    tokio::pin!(connection);

    let result = tokio::select! {
        result = connection.as_mut() => result,
        () = tokio::time::sleep(MAX_CONNECTION_AGE) => {
            connection.as_mut().graceful_shutdown();
            tokio::time::timeout(CLOSE_GRACE, connection.as_mut())
                .await
                .unwrap_or(Ok(()))
        }
    };
    if let Err(error) = result {
        // Slow and idle clients that time out are expected; don't log them.
        if !error.is_timeout() {
            eprintln!("HTTP connection from {peer} failed: {error}");
        }
    }
}
