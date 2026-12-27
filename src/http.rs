//! X requests use NSH's native HTTP client and never forward a bearer token on redirects.
use nsh_core::{
    platform::{HttpCache, HttpRequest},
    prelude::{HttpResponse, fetch, timer},
};
use serde_json::Value;
use std::time::Duration;
use url::form_urlencoded::Serializer;

#[derive(Debug, PartialEq)]
pub enum Error {
    Expired,
    Cancelled,
    Timeout,
    Connection,
    Unavailable,
    RateLimited,
    MissingOperation(&'static str),
    // Only bounded numeric diagnostics may leave the website transport.
    Website { status: u16, code: Option<u16> },
    Message(String),
}

impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Self::Message(s.to_string())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Expired => "Session expired. Sign in again.",
            Self::Cancelled => "Sign-in was cancelled.",
            Self::Timeout => "X took too long to respond. Try again.",
            Self::Connection => "Connection failed. Try again.",
            Self::Unavailable => "X couldn’t complete that request. Try again later.",
            Self::RateLimited => "X rate limit reached. Try again later.",
            Self::MissingOperation(name) => {
                return write!(f, "Xen couldn’t find {name} in X’s website files.");
            }
            Self::Website { status, code } => {
                let reason = match status {
                    301 | 302 | 303 | 307 | 308 => "X redirected the request",
                    403 => "X refused this request",
                    404 => "X couldn’t find the requested resource",
                    422 => "X couldn’t process this request",
                    _ => "X returned an error",
                };
                write!(f, "{reason} (HTTP {status}")?;
                if let Some(code) = code {
                    write!(f, ", X code {code}")?;
                }
                return f.write_str(").");
            }
            Self::Message(s) => s,
        })
    }
}

pub type Result<T> = std::result::Result<T, Error>;
pub const API: &str = "https://api.x.com/2";

pub fn form(params: &[(&str, &str)]) -> String {
    Serializer::new(String::new()).extend_pairs(params).finish()
}

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

pub async fn fetch_response(mut request: HttpRequest, limit: Duration) -> Result<HttpResponse> {
    request.follow_redirects = false;
    request.cache = HttpCache::NoStore;
    futures_lite::future::or(
        async { fetch(request).await.map_err(|_| Error::Connection) },
        async {
            timer(limit).await;
            Err(Error::Timeout)
        },
    )
    .await
}

pub async fn send(request: HttpRequest) -> Result<Value> {
    if !crate::auth::DEVELOPER_SIGN_IN {
        return Err(Error::Cancelled);
    }
    let response = fetch_response(request, REQUEST_TIMEOUT).await?;
    let value = serde_json::from_slice::<Value>(&response.body).unwrap_or(Value::Null);
    if response.ok()
        && !value.is_null()
        && (value.get("data").is_some()
            || value.get("meta").is_some()
            || value.get("errors").is_none())
    {
        return Ok(value);
    }
    Err(match response.status() {
        401 => Error::Expired,
        _ if value["error"] == "invalid_grant" => Error::Expired,
        402 | 403 => "Check X API credits and app permissions.".into(),
        429 => "X rate limit reached. Try again later.".into(),
        status => {
            let message = value["detail"]
                .as_str()
                .or_else(|| value["errors"][0]["message"].as_str())
                .or_else(|| value["error_description"].as_str())
                .map(|s| s.chars().take(240).collect())
                .unwrap_or_else(|| format!("X request failed ({status})."));
            Error::Message(message)
        }
    })
}
