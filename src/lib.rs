//! What Svelte needs around it when you do not use SvelteKit.
//!
//! - [`web`]: renders Svelte pages inside this process
//! - [`isr`]: keeps rendered pages and refreshes them in the background
//! - [`media`]: turns any image into WebP and any video into MP4
//!
//! The `svelte-isr` program (feature `server`) puts these in front of a backend
//! in any language. This library is for doing the same inside a Rust program.
//!
//! Each part is a Cargo feature and works without the others.

#[cfg(feature = "isr")]
pub mod isr;
#[cfg(feature = "media")]
pub mod media;
#[cfg(feature = "web")]
pub mod web;

#[cfg(feature = "isr")]
pub use isr::{Isr, IsrLayer};
#[cfg(feature = "media")]
pub use media::{Asset, Media};
#[cfg(feature = "web")]
pub use web::Web;
