use std::{
    borrow::Cow,
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};

use bytes::Bytes;
use http::{
    HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode, Uri,
    header::{
        ACCEPT_ENCODING, CACHE_CONTROL, CONNECTION, CONTENT_ENCODING, CONTENT_LENGTH, ETAG,
        IF_NONE_MATCH, SET_COOKIE, TRANSFER_ENCODING, VARY,
    },
    request::Parts,
};
use http_body::Body;
use http_body_util::{BodyExt, Either, Full, Limited};
use tower_layer::Layer;
use tower_service::Service;

use super::{BoxError, Isr, Page, RenderError, Revalidate, Served};

const X_ISR: HeaderName = HeaderName::from_static("x-isr");
const X_ISR_TAGS: HeaderName = HeaderName::from_static("x-isr-tags");
const X_ISR_REVALIDATE: HeaderName = HeaderName::from_static("x-isr-revalidate");

type Bypass = Arc<dyn Fn(&Parts) -> bool + Send + Sync>;

#[derive(Clone)]
struct Options {
    isr: Isr,
    query: Arc<[String]>,
    headers: Arc<[HeaderName]>,
    bypass: Option<Bypass>,
    max_page_bytes: usize,
}

/// Puts an [`Isr`] in front of a Tower service such as an Axum router.
///
/// The service behind it only sees what is part of the cache key: the path, and
/// the query parameters and headers listed here. Cookies and `Authorization` are
/// removed, so one visitor's data cannot end up in a page shared with others.
/// Request *extensions* do pass through, because Axum needs them for routing:
/// do not read a user from an extension on these routes.
///
/// A page controls its caching with response headers, which are not sent on:
/// `x-isr-tags: products, product-7` and `x-isr-revalidate: 60`, `never` or `0`.
#[derive(Clone)]
pub struct IsrLayer(Options);

impl IsrLayer {
    pub fn new(isr: Isr) -> Self {
        Self(Options {
            isr,
            query: Arc::new([]),
            headers: Arc::new([]),
            bypass: None,
            max_page_bytes: 8 * 1024 * 1024,
        })
    }

    /// Query parameters that change the page. All others are dropped, so
    /// `?utm_source=x` neither misses the cache nor fills it.
    pub fn query<S: Into<String>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.0.query = names.into_iter().map(Into::into).collect();
        self
    }

    /// Request headers that change the page, such as `accept-language`. Every
    /// different value is a separate page.
    pub fn headers(mut self, names: impl IntoIterator<Item = HeaderName>) -> Self {
        self.0.headers = names.into_iter().collect();
        self
    }

    /// Requests that skip the cache and reach the service unchanged, such as an
    /// editor's preview.
    pub fn bypass(mut self, when: impl Fn(&Parts) -> bool + Send + Sync + 'static) -> Self {
        self.0.bypass = Some(Arc::new(when));
        self
    }

    /// Larger pages count as failed renders. Default 8 MiB.
    pub fn max_page_bytes(mut self, max: usize) -> Self {
        self.0.max_page_bytes = max;
        self
    }
}

impl<S> Layer<S> for IsrLayer {
    type Service = IsrService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        IsrService { inner, options: self.0.clone() }
    }
}

#[derive(Clone)]
pub struct IsrService<S> {
    inner: S,
    options: Options,
}

impl<S, ReqBody, ResBody> Service<Request<ReqBody>> for IsrService<S>
where
    S: Service<Request<ReqBody>, Response = Response<ResBody>> + Clone + Send + Sync + 'static,
    S::Future: Send + 'static,
    S::Error: Into<BoxError>,
    ReqBody: Default + Send + 'static,
    ResBody: Body<Data = Bytes> + Send + 'static,
    ResBody::Error: Into<BoxError>,
{
    type Response = Response<Either<Full<Bytes>, ResBody>>;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<ReqBody>) -> Self::Future {
        // keep the instance that `poll_ready` was called on
        let clone = self.inner.clone();
        let mut ready = std::mem::replace(&mut self.inner, clone);
        let options = self.options.clone();

        let (parts, body) = request.into_parts();
        let cacheable = matches!(parts.method, Method::GET | Method::HEAD)
            && !options.bypass.as_ref().is_some_and(|bypass| bypass(&parts));
        if !cacheable {
            let response = ready.call(Request::from_parts(parts, body));
            return Box::pin(async move { Ok(response.await?.map(Either::Right)) });
        }

        // Give back what `poll_ready` reserved, such as a concurrency permit. The
        // render reserves its own, and would wait forever for the one held here.
        let inner = ready.clone();
        drop(ready);

        Box::pin(async move {
            let (key, shared) = shared_request(&parts, &options);
            let max = options.max_page_bytes;
            let render = move || {
                let mut inner = inner.clone();
                let request = Request::from_parts(shared.clone(), ReqBody::default());
                async move {
                    std::future::poll_fn(|cx| inner.poll_ready(cx)).await.map_err(Into::into)?;
                    let response = inner.call(request).await.map_err(Into::into)?;
                    into_page(response, max).await
                }
            };
            let served = options.isr.get(&key, render).await;
            Ok(respond(&parts, &options, served).map(Either::Left))
        })
    }
}

/// The cache key, and a request that holds nothing beyond that key.
fn shared_request(parts: &Parts, options: &Options) -> (String, Parts) {
    let path = plain(parts.uri.path());
    let query = plain(parts.uri.query().unwrap_or_default());
    let mut pairs: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair.split('=').next().unwrap_or_default();
            options.query.iter().any(|allowed| allowed == name)
        })
        .collect();
    // stable: `a=1&a=2` keeps its order, `b=1&a=1` equals `a=1&b=1`
    pairs.sort_by_key(|pair| pair.split('=').next());

    let mut key = path.into_owned();
    if !pairs.is_empty() {
        key.push('?');
        key.push_str(&pairs.join("&"));
    }

    let mut shared = parts.clone();
    shared.method = Method::GET;
    // a part of a valid URI, so this always parses
    shared.uri = Uri::try_from(key.as_str()).unwrap_or_else(|_| parts.uri.clone());
    shared.headers = HeaderMap::new();
    for name in options.headers.iter() {
        for value in parts.headers.get_all(name) {
            shared.headers.append(name, value.clone());
            key.push('\0');
            key.push_str(name.as_str());
            key.push(':');
            // escaped, so different bytes stay different and NUL stays a separator
            key.extend(value.as_bytes().escape_ascii().map(char::from));
        }
    }
    (key, shared)
}

/// Letters, digits, `-`, `_` and `~` mean the same as `%61` and so on. Written one
/// way only, or a page would be kept many times and expired only once.
fn plain(text: &str) -> Cow<'_, str> {
    if !text.contains('%') {
        return text.into();
    }
    let mut parts = text.split('%');
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let code = part.get(..2).and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(byte) if byte.is_ascii_alphanumeric() || b"-_~".contains(&byte) => {
                result.push(byte.into());
                result.push_str(&part[2..]);
            }
            Some(_) => {
                result.push('%');
                result.push_str(&part[..2].to_ascii_uppercase());
                result.push_str(&part[2..]);
            }
            None => {
                result.push('%');
                result.push_str(part);
            }
        }
    }
    result.into()
}

async fn into_page<B>(response: Response<B>, max: usize) -> Result<Page, BoxError>
where
    B: Body<Data = Bytes> + Send,
    B::Error: Into<BoxError>,
{
    let (parts, body) = response.into_parts();
    let body = Limited::new(body, max).collect().await?.to_bytes();
    let mut headers = parts.headers;

    let tags = headers
        .get_all(X_ISR_TAGS)
        .iter()
        .filter_map(|value| std::str::from_utf8(value.as_bytes()).ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect();

    let private = headers.get_all(CACHE_CONTROL).iter().any(|value| {
        value.to_str().is_ok_and(|value| {
            value.split(',').any(|directive| {
                let name = directive.split('=').next().unwrap_or_default().trim();
                name.eq_ignore_ascii_case("private") || name.eq_ignore_ascii_case("no-store")
            })
        })
    });
    let revalidate = match headers.get(X_ISR_REVALIDATE).map(HeaderValue::to_str) {
        _ if private => Revalidate::NoStore,
        None => Revalidate::Default,
        Some(Ok("0")) => Revalidate::NoStore,
        Some(Ok("never")) => Revalidate::OnDemand,
        Some(value) => {
            let seconds = value.ok().and_then(|value| value.parse().ok());
            let seconds = seconds.ok_or("x-isr-revalidate must be seconds, `never` or `0`")?;
            Revalidate::After(Duration::from_secs(seconds))
        }
    };

    for name in [
        X_ISR_TAGS,
        X_ISR_REVALIDATE,
        // the page is shared, so a cookie in it would go to everyone
        SET_COOKIE,
        // describe the original transfer, not ours
        CONNECTION,
        CONTENT_LENGTH,
        TRANSFER_ENCODING,
        // computed from the body
        ETAG,
    ] {
        headers.remove(name);
    }

    Ok(Page { status: parts.status, headers, body, revalidate, tags })
}

fn respond(
    parts: &Parts,
    options: &Options,
    served: Result<Served, RenderError>,
) -> Response<Full<Bytes>> {
    let accepted = parts.headers.get(ACCEPT_ENCODING);
    let accepted = accepted.and_then(|value| value.to_str().ok()).unwrap_or_default();
    let mut encoding = None;
    let mut varies = false;
    let (status, page_headers, body, etag, x_isr) = match served {
        Ok(served) => {
            let page = served.page;
            let mut etag = served.etag;
            varies = page.body.is_compressed();
            let mut body = None;
            if let Some((name, smaller)) = page.body.pick(accepted) {
                body = Some(smaller);
                // different bytes need a different tag
                let tag = etag.to_str().expect("made from hex").trim_matches('"');
                etag = HeaderValue::from_str(&format!("\"{tag}-{name}\"")).expect("still valid");
                encoding = Some(name);
            }
            let body = body.unwrap_or_else(|| page.body());
            (page.status, page.headers.clone(), body, Some(etag), served.status.as_str())
        }
        Err(RenderError::Response(page)) => {
            (page.status, page.headers.clone(), page.body.clone(), None, "ERROR")
        }
        Err(error) => {
            let page = Page::html(Bytes::new());
            let status = match error {
                RenderError::TimedOut => StatusCode::GATEWAY_TIMEOUT,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            (status, page.headers, page.body, None, "ERROR")
        }
    };

    let unchanged = status == StatusCode::OK
        && etag.as_ref().is_some_and(|etag| matches_etag(&parts.headers, etag));
    let length = body.len();

    let mut response = Response::new(if parts.method == Method::HEAD || unchanged {
        Full::default()
    } else {
        Full::new(body)
    });
    *response.status_mut() = if unchanged { StatusCode::NOT_MODIFIED } else { status };

    let headers = response.headers_mut();
    *headers = page_headers;
    headers.insert(X_ISR, HeaderValue::from_static(x_isr));
    if let Some(encoding) = encoding {
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static(encoding));
    }
    if varies {
        headers.append(VARY, HeaderValue::from_name(ACCEPT_ENCODING));
    }
    match etag {
        Some(etag) => {
            headers.insert(ETAG, etag);
            // Browsers must ask again, or an invalidation would not reach them.
            // With the ETag that costs a 304 without a body.
            headers
                .entry(CACHE_CONTROL)
                .or_insert(HeaderValue::from_static("public, max-age=0, must-revalidate"));
        }
        None => {
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        }
    }
    for name in options.headers.iter() {
        headers.append(VARY, HeaderValue::from_name(name.clone()));
    }
    if parts.method == Method::HEAD && !unchanged {
        headers.insert(CONTENT_LENGTH, length.into());
    }
    response
}

fn matches_etag(headers: &HeaderMap, etag: &HeaderValue) -> bool {
    headers.get_all(IF_NONE_MATCH).iter().filter_map(|value| value.to_str().ok()).any(|value| {
        value.split(',').map(str::trim).any(|candidate| {
            candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == etag
        })
    })
}
