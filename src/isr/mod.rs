//! ISR (incremental static regeneration).
//!
//! [`Isr`] is the cache itself and works with any async render function.
//! [`IsrLayer`] puts it in front of a Tower/Axum service.

mod cache;
mod compress;
mod disk;
mod layer;
mod tags;

pub use cache::{BoxError, Config, Isr, Kept, Page, RenderError, Revalidate, Served, Status};
pub use layer::{IsrLayer, IsrService};
