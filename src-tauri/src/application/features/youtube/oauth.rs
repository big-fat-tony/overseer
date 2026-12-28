//! Google sign-in for an installed app: the browser opens Google's consent page, Google redirects
//! to a one-shot listener on 127.0.0.1, and the code is exchanged with a PKCE verifier.
//! The refresh token (and the OAuth client secret) live in the Windows Credential Manager.

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::Rng;
use reqwest::Url;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
/// Upload videos, and read the channel's name to show which account is signed in.
pub const SCOPES: &str =
    "https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.readonly https://www.googleapis.com/auth/youtube.force-ssl";

const KEYRING_SERVICE: &str = "overseer-youtube";
const KEY_REFRESH: &str = "refresh-token";
const KEY_SECRET: &str = "client-secret";
/// A Riot Games developer API key, for the full match data (rune shards, item times).
const KEY_RIOT: &str = "riot-api-key";

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

const UNRESERVED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";

pub fn random_string(len: usize) -> String {
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| UNRESERVED[rng.gen_range(0..UNRESERVED.len())] as char)
        .collect()
}

pub fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

impl Pkce {
    pub fn new() -> Self {
        let verifier = random_string(64);
        let challenge = challenge_for(&verifier);
        Self {
            verifier,
            challenge,
        }
    }
}

pub fn auth_url(client_id: &str, redirect_uri: &str, challenge: &str, state: &str) -> String {
    Url::parse_with_params(
        AUTH_URL,
        [
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("scope", SCOPES),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
            ("state", state),
            // a refresh token, every time (Google only sends one on consent)
            ("access_type", "offline"),
            ("prompt", "consent"),
        ],
    )
    .expect("static auth url")
    .to_string()
}

#[derive(Debug, PartialEq)]
pub enum Callback {
    Code(String),
    Denied(String),
    /// Not the redirect (a favicon request, say): keep listening.
    Other,
}

/// Read the redirect's request line, `GET /?state=…&code=… HTTP/1.1`.
pub fn parse_callback(request_line: &str, expected_state: &str) -> Result<Callback> {
    let target = request_line.split_whitespace().nth(1).unwrap_or("");
    let url = Url::parse(&format!("http://127.0.0.1{target}"))
        .map_err(|e| anyhow!("bad redirect: {e}"))?;
    if url.path() != "/" {
        return Ok(Callback::Other);
    }
    let get = |k: &str| {
        url.query_pairs()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.into_owned())
    };
    if get("code").is_none() && get("error").is_none() {
        return Ok(Callback::Other);
    }
    if get("state").as_deref() != Some(expected_state) {
        bail!("the sign-in answer did not match this request (state mismatch); try again");
    }
    if let Some(err) = get("error") {
        return Ok(Callback::Denied(err));
    }
    Ok(Callback::Code(get("code").unwrap_or_default()))
}

const PAGE_OK: &str = "<!doctype html><meta charset=utf-8><title>overseer</title>\
<body style=\"font-family:sans-serif;padding:3em\"><h2>Signed in to YouTube.</h2>\
<p>You can close this tab and go back to overseer.</p>";
const PAGE_FAIL: &str = "<!doctype html><meta charset=utf-8><title>overseer</title>\
<body style=\"font-family:sans-serif;padding:3em\"><h2>Sign-in was not completed.</h2>\
<p>Go back to overseer and try again.</p>";

/// Wait for Google's redirect on `listener` and return the authorization code.
pub async fn wait_for_code(
    listener: TcpListener,
    state: &str,
    timeout: Duration,
) -> Result<String> {
    tokio::time::timeout(timeout, async {
        loop {
            let (mut sock, _) = listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let mut len = 0;
            while len < buf.len() {
                let n = sock.read(&mut buf[len..]).await?;
                if n == 0 {
                    break;
                }
                len += n;
                if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&buf[..len]);
            let line = text.lines().next().unwrap_or("");
            let parsed = parse_callback(line, state);
            let (status, body) = match &parsed {
                Ok(Callback::Code(_)) => ("200 OK", PAGE_OK),
                Ok(Callback::Other) => ("404 Not Found", ""),
                _ => ("200 OK", PAGE_FAIL),
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
            match parsed? {
                Callback::Code(c) => return Ok(c),
                Callback::Denied(e) => bail!("Google sign-in was cancelled or refused ({e})"),
                Callback::Other => continue,
            }
        }
    })
    .await
    .map_err(|_| anyhow!("timed out waiting for the browser sign-in"))?
}

#[derive(Debug, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub expires_in: Option<i64>,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenError {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

/// The refresh token was revoked or has expired: sign in again.
#[derive(Debug)]
pub struct SignedOut(pub String);

impl std::fmt::Display for SignedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SignedOut {}

async fn token_request(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<TokenResponse> {
    let resp = http
        .post(TOKEN_URL)
        .form(form)
        .send()
        .await
        .context("contacting Google")?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        return serde_json::from_str(&body).context("reading Google's token answer");
    }
    match serde_json::from_str::<TokenError>(&body) {
        Ok(e) if e.error == "invalid_grant" => Err(SignedOut(format!(
            "Google no longer accepts the saved sign-in ({}); sign in again",
            e.error_description.unwrap_or(e.error)
        ))
        .into()),
        Ok(e) => bail!(
            "Google refused the token request: {} {}",
            e.error,
            e.error_description.unwrap_or_default()
        ),
        Err(_) => bail!("Google refused the token request: HTTP {status}"),
    }
}

pub async fn exchange_code(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<TokenResponse> {
    token_request(
        http,
        &[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", code),
            ("code_verifier", verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
        ],
    )
    .await
}

pub async fn refresh(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<TokenResponse> {
    token_request(
        http,
        &[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ],
    )
    .await
}

pub async fn revoke(http: &reqwest::Client, token: &str) {
    let _ = http
        .post(REVOKE_URL)
        .form(&[("token", token)])
        .timeout(Duration::from_secs(10))
        .send()
        .await;
}

/// Secrets in the OS credential store (Windows Credential Manager).
pub mod vault {
    use super::*;

    fn entry(key: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(KEYRING_SERVICE, key).map_err(|e| anyhow!("credential store: {e}"))
    }

    fn get(key: &str) -> Result<Option<String>> {
        match entry(key)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(anyhow!("reading the credential store: {e}")),
        }
    }

    fn set(key: &str, value: &str) -> Result<()> {
        entry(key)?
            .set_password(value)
            .map_err(|e| anyhow!("writing the credential store: {e}"))
    }

    fn delete(key: &str) -> Result<()> {
        match entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(anyhow!("clearing the credential store: {e}")),
        }
    }

    pub fn refresh_token() -> Result<Option<String>> {
        get(KEY_REFRESH)
    }

    pub fn set_refresh_token(token: &str) -> Result<()> {
        set(KEY_REFRESH, token)
    }

    pub fn clear_refresh_token() -> Result<()> {
        delete(KEY_REFRESH)
    }

    pub fn client_secret() -> Result<Option<String>> {
        get(KEY_SECRET)
    }

    pub fn set_client_secret(secret: &str) -> Result<()> {
        if secret.is_empty() {
            delete(KEY_SECRET)
        } else {
            set(KEY_SECRET, secret)
        }
    }

    pub fn riot_api_key() -> Result<Option<String>> {
        get(KEY_RIOT)
    }

    pub fn set_riot_api_key(key: &str) -> Result<()> {
        if key.is_empty() {
            delete(KEY_RIOT)
        } else {
            set(KEY_RIOT, key)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_base64url_sha256() {
        // computed independently with Python's hashlib
        assert_eq!(
            challenge_for("dBjftJeZ4CVP-mJ92K9oQZFuZKvIa6-q9Kr5kAQEe9JQkbXjXQ1rGp0OVCB2D8c"),
            "t-XMlJNLd3ht5JWOVV6KZJvNIk8MsX61g-KdgpJFmdU"
        );
        let p = Pkce::new();
        assert_eq!(p.verifier.len(), 64);
        assert!(p.verifier.bytes().all(|b| UNRESERVED.contains(&b)));
        assert_eq!(p.challenge, challenge_for(&p.verifier));
    }

    #[test]
    fn auth_url_carries_pkce_and_offline_access() {
        let u = Url::parse(&auth_url(
            "id.apps.googleusercontent.com",
            "http://127.0.0.1:5555",
            "chal",
            "st",
        ))
        .unwrap();
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["client_id"], "id.apps.googleusercontent.com");
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:5555");
        assert_eq!(q["code_challenge"], "chal");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["access_type"], "offline");
        assert_eq!(q["state"], "st");
        assert!(q["scope"].contains("youtube.upload"));
    }

    #[test]
    fn callback_parsing() {
        assert_eq!(
            parse_callback("GET /?state=st&code=4%2F0Ab&scope=x HTTP/1.1", "st").unwrap(),
            Callback::Code("4/0Ab".into())
        );
        assert_eq!(
            parse_callback("GET /?error=access_denied&state=st HTTP/1.1", "st").unwrap(),
            Callback::Denied("access_denied".into())
        );
        assert_eq!(
            parse_callback("GET /favicon.ico HTTP/1.1", "st").unwrap(),
            Callback::Other
        );
        assert!(parse_callback("GET /?state=evil&code=x HTTP/1.1", "st").is_err());
    }

    #[tokio::test]
    async fn loopback_listener_returns_the_code() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        // (no limit: how long the browser takes is not what is tested)
        let waiter =
            tokio::spawn(async move { wait_for_code(listener, "st", Duration::MAX).await });
        let http = reqwest::Client::new();
        let fav = http
            .get(format!("http://127.0.0.1:{port}/favicon.ico"))
            .send()
            .await
            .unwrap();
        assert_eq!(fav.status(), 404);
        let page = http
            .get(format!("http://127.0.0.1:{port}/?state=st&code=abc"))
            .send()
            .await
            .unwrap();
        assert!(page.text().await.unwrap().contains("Signed in"));
        assert_eq!(waiter.await.unwrap().unwrap(), "abc");
    }
}
