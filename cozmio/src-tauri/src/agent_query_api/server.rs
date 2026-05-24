use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::State;
use axum::http::{header::AUTHORIZATION, HeaderMap, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use tokio::net::TcpListener;

use super::auth::{ensure_token, validate_token};
use super::handlers::{self, AppState, ErrorResponse};
use crate::fact_stream::reader::FactStreamReader;
use crate::screen_memory::http_api::handlers as sm_handlers;

#[derive(Clone)]
struct AuthState {
    data_dir: PathBuf,
}

pub struct QueryApiServer {
    reader: FactStreamReader,
    data_dir: PathBuf,
}

impl QueryApiServer {
    pub fn new(reader: FactStreamReader, data_dir: PathBuf) -> Self {
        Self { reader, data_dir }
    }

    pub async fn serve(self) -> Result<(), Box<dyn std::error::Error>> {
        let _token = ensure_token(&self.data_dir)?;

        // Initialize screen memory schema
        let sm_paths =
            crate::screen_memory::paths::ScreenMemoryPaths::from_data_dir(&self.data_dir);
        if let Err(e) = crate::screen_memory::storage::schema::ensure_schema(&sm_paths.db_path) {
            log::error!("Failed to initialize screen memory schema: {}", e);
        } else {
            log::info!("Screen memory schema initialized at {:?}", sm_paths.db_path);
        }

        let state = AppState {
            reader: Arc::new(self.reader),
            data_dir: self.data_dir.clone(),
        };
        let auth_state = AuthState {
            data_dir: self.data_dir.clone(),
        };

        let router = Router::new()
            // Layer 1 routes (unchanged)
            .route("/timeline", get(handlers::list_timeline))
            .route("/timeline/cursor", get(handlers::cursor))
            .route("/timeline/visual/:id", get(handlers::visual))
            // Layer 2 tool routes
            .route("/tools/search_ocr", get(sm_handlers::search_ocr_handler))
            .route(
                "/tools/list_segments",
                get(sm_handlers::list_segments_handler),
            )
            .route(
                "/tools/read_segment",
                get(sm_handlers::read_segment_handler),
            )
            .route(
                "/tools/get_screenshot",
                get(sm_handlers::get_screenshot_handler),
            )
            .route(
                "/tools/get_neighbors",
                get(sm_handlers::get_neighbors_handler),
            )
            // Curator read-only tools (shared with Recall agent)
            .route(
                "/tools/read_memory",
                get(crate::memory_curator::http_handlers::read_memory_handler),
            )
            .route(
                "/tools/grep_memory",
                get(crate::memory_curator::http_handlers::grep_memory_handler),
            )
            .route(
                "/tools/read_trace",
                get(crate::memory_curator::http_handlers::read_trace_handler),
            )
            // Health (extended with screen_memory)
            .route("/health", get(health_handler_extended))
            .layer(middleware::from_fn_with_state(auth_state, auth_middleware))
            .with_state(state);

        let (listener, bound_addr) = bind_first_available(9876, 9886).await?;
        write_api_endpoint(&self.data_dir, bound_addr)?;
        axum::serve(listener, router).await?;
        Ok(())
    }
}

async fn auth_middleware(
    State(state): State<AuthState>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    if req.uri().path() == "/health" {
        return next.run(req).await;
    }

    let token = extract_bearer_token(req.headers());
    let Some(token) = token else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse {
                error: "missing_token".into(),
                detail: None,
            }),
        )
            .into_response();
    };

    if !validate_token(&token, &state.data_dir) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse {
                error: "invalid_token".into(),
                detail: None,
            }),
        )
            .into_response();
    }

    next.run(req).await
}

#[derive(Serialize)]
struct ExtendedHealthResponse {
    ok: bool,
    version: String,
    screen_memory: sm_handlers::ScreenMemoryHealthExt,
}

async fn health_handler_extended() -> Json<ExtendedHealthResponse> {
    let sm_health = sm_handlers::screen_memory_health_stats();
    Json(ExtendedHealthResponse {
        ok: true,
        version: env!("CARGO_PKG_VERSION").to_string(),
        screen_memory: sm_health,
    })
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    let header = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let token = header.strip_prefix("Bearer ")?;
    Some(token.trim().to_string())
}

async fn bind_first_available(
    start_port: u16,
    end_port: u16,
) -> Result<(TcpListener, SocketAddr), Box<dyn std::error::Error>> {
    for port in start_port..=end_port {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        match TcpListener::bind(addr).await {
            Ok(listener) => return Ok((listener, addr)),
            Err(_) => continue,
        }
    }
    Err(format!("no free port in range {}-{}", start_port, end_port).into())
}

fn write_api_endpoint(data_dir: &Path, addr: SocketAddr) -> std::io::Result<()> {
    let cozmio_dir = data_dir.join("cozmio");
    std::fs::create_dir_all(&cozmio_dir)?;
    std::fs::write(cozmio_dir.join("api_endpoint"), addr.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_bearer_token() {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, "Bearer test-token".parse().unwrap());
        assert_eq!(
            extract_bearer_token(&headers).as_deref(),
            Some("test-token")
        );
    }

    #[test]
    fn test_extract_bearer_token_missing() {
        let headers = HeaderMap::new();
        assert!(extract_bearer_token(&headers).is_none());
    }

    #[tokio::test]
    async fn test_bind_first_available() {
        let result = bind_first_available(9976, 9978).await;
        assert!(result.is_ok());
        let (_listener, addr) = result.unwrap();
        assert!((9976..=9978).contains(&addr.port()));
    }
}
