use std::time::{Duration, Instant};

use axum::http::HeaderMap;
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use tokio::sync::RwLock;

use crate::error::{AppError, AppResult};

const LOCAL_OWNER: &str = "local-owner";

#[derive(Clone)]
struct CachedKeys {
    fetched_at: Instant,
    keys: Vec<Jwk>,
}

#[derive(Debug, Deserialize)]
struct JwkSet {
    keys: Vec<Jwk>,
}

#[derive(Debug, Clone, Deserialize)]
struct Jwk {
    kid: Option<String>,
    kty: String,
    n: Option<String>,
    e: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IdentityClaims {
    sub: String,
    ver: Option<u8>,
}

static KEY_CACHE: std::sync::OnceLock<RwLock<Option<CachedKeys>>> = std::sync::OnceLock::new();

fn cache() -> &'static RwLock<Option<CachedKeys>> {
    KEY_CACHE.get_or_init(|| RwLock::new(None))
}

fn published_app_id() -> Option<String> {
    let app_id = std::env::var("CURSOR_APP_ID").unwrap_or_default();
    let app_id = app_id.trim();
    if app_id.is_empty() {
        None
    } else {
        Some(app_id.to_string())
    }
}

pub async fn owner_from_headers(headers: &HeaderMap) -> AppResult<String> {
    let Some(app_id) = published_app_id() else {
        return Ok(LOCAL_OWNER.to_string());
    };
    let token = headers
        .get("x-cursor-identity-v2")
        .or_else(|| headers.get("x-cursor-identity"))
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(AppError::Unauthorized)?;
    let from_v2 = headers.get("x-cursor-identity-v2").is_some();
    verify_token(token, &app_id, from_v2).await
}

async fn verify_token(token: &str, app_id: &str, from_v2: bool) -> AppResult<String> {
    let header = decode_header(token).map_err(|_| AppError::Unauthorized)?;
    if header.alg != Algorithm::RS256 {
        return Err(AppError::Unauthorized);
    }
    let keys = load_keys().await?;
    let jwk = keys
        .iter()
        .find(|key| {
            key.kty == "RSA"
                && match (&header.kid, &key.kid) {
                    (Some(want), Some(have)) => want == have,
                    (None, _) => true,
                    _ => false,
                }
        })
        .ok_or(AppError::Unauthorized)?;
    let n = jwk.n.as_deref().ok_or(AppError::Unauthorized)?;
    let e = jwk.e.as_deref().ok_or(AppError::Unauthorized)?;
    let decoding = DecodingKey::from_rsa_components(n, e).map_err(|_| AppError::Unauthorized)?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&[app_id]);
    if let Ok(issuer) = std::env::var("CURSOR_APP_IDENTITY_ISSUER") {
        let issuer = issuer.trim().trim_end_matches('/').to_string();
        if !issuer.is_empty() {
            validation.set_issuer(&[issuer]);
        }
    }
    let data = decode::<IdentityClaims>(token, &decoding, &validation)
        .map_err(|_| AppError::Unauthorized)?;
    if from_v2 && data.claims.ver != Some(2) {
        return Err(AppError::Unauthorized);
    }
    let sub = data.claims.sub.trim();
    if sub.is_empty() {
        return Err(AppError::Unauthorized);
    }
    Ok(sub.to_string())
}

async fn load_keys() -> AppResult<Vec<Jwk>> {
    {
        let guard = cache().read().await;
        if let Some(cached) = guard.as_ref() {
            if cached.fetched_at.elapsed() < Duration::from_secs(300) {
                return Ok(cached.keys.clone());
            }
        }
    }
    let issuer = std::env::var("CURSOR_APP_IDENTITY_ISSUER").unwrap_or_default();
    let issuer = issuer.trim().trim_end_matches('/');
    if issuer.is_empty() {
        return Err(AppError::Unauthorized);
    }
    let url = format!("{issuer}/keys");
    let response = reqwest::Client::new()
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .map_err(|_| AppError::Unauthorized)?;
    if !response.status().is_success() {
        return Err(AppError::Unauthorized);
    }
    let set = response
        .json::<JwkSet>()
        .await
        .map_err(|_| AppError::Unauthorized)?;
    let mut guard = cache().write().await;
    *guard = Some(CachedKeys {
        fetched_at: Instant::now(),
        keys: set.keys.clone(),
    });
    Ok(set.keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_requests_use_the_local_owner() {
        std::env::remove_var("CURSOR_APP_ID");
        let owner = owner_from_headers(&HeaderMap::new()).await.unwrap();
        assert_eq!(owner, "local-owner");
    }
}
