use std::{
    convert::Infallible,
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use bytes::Bytes;
use http::{HeaderValue, Method, Request, Response, StatusCode, header};
use http_body_util::{BodyExt, Empty, combinators::UnsyncBoxBody};
use tower_http::services::ServeFile;

use super::{Store, is_id};

/// Serves converted files, with byte ranges, which Safari needs to play video.
#[derive(Clone)]
pub struct MediaService(Arc<Store>);

impl MediaService {
    pub(super) fn new(store: Arc<Store>) -> Self {
        Self(store)
    }
}

type Body = UnsyncBoxBody<Bytes, std::io::Error>;

impl<B: Send + 'static> tower_service::Service<Request<B>> for MediaService {
    type Response = Response<Body>;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        let store = self.0.clone();
        Box::pin(async move {
            let file = request
                .uri()
                .path()
                .trim_start_matches('/')
                .split_once('/')
                .filter(|(id, name)| is_id(id) && is_public(name))
                .map(|(id, name)| store.dir(id).join(name));
            let (Some(path), &Method::GET | &Method::HEAD) = (file, request.method()) else {
                return Ok(not_found());
            };
            let Ok(response) = ServeFile::new(path).try_call(request).await else {
                return Ok(not_found());
            };
            let mut response = response.map(BodyExt::boxed_unsync);
            if response.status() == StatusCode::NOT_FOUND {
                return Ok(not_found());
            }
            let headers = response.headers_mut();
            // the id is the hash of the content, so a file never changes
            headers.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
            headers.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            Ok(response)
        })
    }
}

/// Only finished files: not the original, the description or a `.part`.
fn is_public(name: &str) -> bool {
    name.split_once('.').is_some_and(|(stem, extension)| {
        stem.bytes().all(|byte| byte.is_ascii_alphanumeric()) && matches!(extension, "webp" | "mp4")
    })
}

fn not_found() -> Response<Body> {
    let mut response = Response::new(Empty::new().map_err(|never| match never {}).boxed_unsync());
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}
