//! Probe: what rustypipe's two playlist readers say about a list id.
//! Run with: cargo run --example list_probe -- <list id>...

use rustypipe::{client::RustyPipe, param::Country};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rp = RustyPipe::builder()
        .storage_dir(std::env::temp_dir().join("musify-server").join("spike"))
        .country(Country::Vn)
        .build()?;
    for id in std::env::args().skip(1) {
        match rp.query().music_playlist(&id).await {
            Ok(list) => println!(
                "{id} music: {} ({} tracks)",
                list.name,
                list.tracks.items.len()
            ),
            Err(error) => println!("{id} music: {error:?}"),
        }
        match rp.query().music_radio(&id).await {
            Ok(mut radio) => {
                let _ = radio.extend_limit(rp.query(), 200).await;
                let first: Vec<_> = radio.items.iter().take(3).map(|t| t.name.clone()).collect();
                println!(
                    "{id} radio: {} tracks, exhausted {}, first {first:?}",
                    radio.items.len(),
                    radio.is_exhausted()
                );
            }
            Err(error) => println!("{id} radio: {error}"),
        }
        match rp.query().playlist(&id).await {
            Ok(list) => println!(
                "{id} plain: {} ({} videos)",
                list.name,
                list.videos.items.len()
            ),
            Err(error) => println!("{id} plain: {error}"),
        }
    }
    Ok(())
}
