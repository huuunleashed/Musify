//! Spike: what does rustypipe return for the things the API needs?
//!
//!   cargo run --example ytm_spike
//!
//! Prints a chart playlist, a track search and an artist search, so the output
//! can be compared with what the Express server returns for the same inputs.

use rustypipe::client::RustyPipe;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rp = RustyPipe::builder()
        .storage_dir(std::env::temp_dir().join("musify-rustypipe"))
        .build()?;

    let mut playlist = rp
        .query()
        .music_playlist("PL4fGSI1pDJn4bRKr6tjRWaGlqRg_zY_is")
        .await?;
    playlist.tracks.extend_limit(rp.query(), 100).await?;
    println!(
        "playlist: {:?} ({} tracks)",
        playlist.name,
        playlist.tracks.items.len()
    );
    for track in playlist.tracks.items.iter().take(4) {
        println!(
            "  {} | {} | {:?} | {:?}s | {:?}",
            track.id,
            track.name,
            track
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            track.duration,
            track.cover.last().map(|t| t.url.as_str()),
        );
    }

    let tracks = rp.query().music_search_tracks("son tung").await?;
    println!(
        "search tracks: {} items, corrected={:?}",
        tracks.items.items.len(),
        tracks.corrected_query
    );
    for track in tracks.items.items.iter().take(3) {
        println!(
            "  {} | {} | {:?} | {:?}s | {:?}",
            track.id,
            track.name,
            track
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            track.duration,
            track.cover.last().map(|t| t.url.as_str()),
        );
    }

    let artists = rp.query().music_search_artists("son tung").await?;
    for artist in artists.items.items.iter().take(2) {
        println!(
            "  artist {} | {} | subs={:?}",
            artist.id, artist.name, artist.subscriber_count
        );
    }
    Ok(())
}
