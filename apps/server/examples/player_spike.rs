//! Probe: how much of a track does YouTube's CDN serve from the address the
//! InnerTube player gives, for each audio encoding and each client type?
//!
//! The stream path is built on what this measured (see the `rust-server`
//! skill). YouTube changes these rules; run it again when streams start failing.
//!
//!     cargo run --example player_spike -- <video id>...
//!     cargo run --example player_spike -- --all-clients <video id>...

use std::time::Instant;

use rustypipe::{
    client::{ClientType, RustyPipe},
    param::Country,
};

const MB: u64 = 1024 * 1024;

async fn probe(http: &reqwest::Client, url: &str, range: &str) -> String {
    match http.get(url).header("Range", range).send().await {
        Ok(response) => {
            let status = response.status().as_u16();
            let body = response.bytes().await.map(|b| b.len()).unwrap_or(0);
            format!("{status} ({body} B)")
        }
        Err(error) => format!("failed: {error}"),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut ids: Vec<String> = std::env::args().skip(1).collect();
    let all_clients = ids.first().is_some_and(|arg| arg == "--all-clients");
    if all_clients {
        ids.remove(0);
    }
    if ids.is_empty() {
        ids.push("qHpE45b4INk".to_owned());
    }
    // The server uses the iOS client: the only one that resolves with rustypipe 0.11.4.
    let clients: &[ClientType] = if all_clients {
        &[
            ClientType::Ios,
            ClientType::Android,
            ClientType::Tv,
            ClientType::Mobile,
            ClientType::Desktop,
        ]
    } else {
        &[ClientType::Ios]
    };

    // Kept out of the source tree: the client writes its cache and error reports here.
    let rp = RustyPipe::builder()
        .storage_dir(std::env::temp_dir().join("musify-server").join("spike"))
        .country(Country::Vn)
        .build()?;
    let http = reqwest::Client::new();

    for id in ids {
        println!("{id}");
        for client in clients {
            let started = Instant::now();
            let player = match rp.query().player_from_client(&id, *client).await {
                Ok(player) => player,
                Err(error) => {
                    println!("  {client:?}: failed in {:?}: {error}", started.elapsed());
                    continue;
                }
            };
            println!("  {client:?}: resolved in {:?}", started.elapsed());
            // Every encoding: how much of its start is served, and anything after?
            for stream in &player.audio_streams {
                let bytes_per_second = (stream.average_bitrate / 8).max(1);
                let small = probe(&http, &stream.url, "bytes=0-65535").await;
                let half = probe(&http, &stream.url, "bytes=0-524287").await;
                let first = probe(&http, &stream.url, "bytes=0-1048575").await;
                let second = probe(&http, &stream.url, &format!("bytes={MB}-{}", 2 * MB - 1)).await;
                let rest = probe(&http, &stream.url, &format!("bytes={MB}-")).await;
                println!(
                    "    itag {} ({} bytes, {bytes_per_second} B/s, 1 MB = {} s):",
                    stream.itag,
                    stream.size,
                    MB / u64::from(bytes_per_second)
                );
                println!("      first 64 KB {small} | 512 KB {half} | 1 MB {first}");
                println!("      second MB {second} | everything after the first MB {rest}");
            }
        }
    }
    Ok(())
}
