//! Converts files and prints what a Svelte component would receive:
//! `cargo run --release --example convert -- out photo.heic clip.mov`

use std::time::Duration;

use svelte_isr::{
    Asset, Media,
    media::{Config, VideoStatus},
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().ok_or("usage: convert <folder> <file>...")?;
    let mut config = Config::new(&dir);
    config.url = dir;
    // made in the background, and this program ends before that
    config.avif = false;
    let media = Media::with_config(config).await?;
    for file in args {
        let mut asset = media.save_file(&file).await?;
        while matches!(&asset, Asset::Video(video) if video.status == VideoStatus::Processing) {
            tokio::time::sleep(Duration::from_millis(200)).await;
            asset = media.get(asset.id()).await?;
        }
        println!("{}", serde_json::to_string_pretty(&asset)?);
    }
    Ok(())
}
