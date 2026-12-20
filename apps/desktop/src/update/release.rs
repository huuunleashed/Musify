//! Only a stable Windows tag, its exact installer and two matching published
//! digests can produce a package. No tag or asset name becomes a local path.

use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

pub(super) struct Package {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub digest: [u8; 32],
}

fn version(raw: &str) -> Option<[u32; 3]> {
    let mut parts = raw.split('.');
    let mut result = [0; 3];
    for number in &mut result {
        let part = parts.next()?;
        *number = part.parse().ok()?;
        if part != number.to_string() {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

fn sha256(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        let pair = &hex[2 * i..2 * i + 2];
        if !pair.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

fn notes_hash(notes: &str) -> Option<[u8; 32]> {
    let mut lines = notes
        .lines()
        .filter_map(|line| line.trim().strip_prefix("SHA-256 của bộ cài: "));
    let value = lines.next()?;
    if lines.next().is_some() {
        return None;
    }
    sha256(value.strip_prefix('`')?.strip_suffix('`')?)
}

pub(super) fn select(
    releases: Vec<Release>,
    installed: &str,
) -> Result<Option<Package>, &'static str> {
    let current = version(installed).ok_or("update: unrecognized local version")?;
    let (newest, release) = releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| Some((version(r.tag_name.strip_prefix("windows-v")?)?, r)))
        .max_by_key(|(v, _)| *v)
        .ok_or("update: no stable Windows releases")?;
    if newest <= current {
        return Ok(None);
    }
    let version = release.tag_name["windows-v".len()..].to_owned();
    let name = format!("Musify-Setup-{version}.exe");
    let url = format!(
        "https://github.com/huuunleashed/Musify/releases/download/windows-v{version}/{name}"
    );
    let mut matches = release.assets.iter().filter(|a| a.name == name);
    let asset = matches.next().ok_or("update: installer unavailable")?;
    if matches.next().is_some()
        || asset.state != "uploaded"
        || asset.browser_download_url != url
        || !(1..=128 << 20).contains(&asset.size)
    {
        return Err("update: unexpected installer metadata");
    }
    let digest = release
        .body
        .as_deref()
        .and_then(notes_hash)
        .ok_or("update: missing installer checksum")?;
    let published = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .and_then(sha256);
    if published != Some(digest) {
        return Err("update: GitHub digest missing or disagrees with notes");
    }
    Ok(Some(Package {
        version,
        url,
        size: asset.size,
        digest,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn release(v: &str) -> Release {
        let name = format!("Musify-Setup-{v}.exe");
        Release {
            tag_name: format!("windows-v{v}"),
            draft: false,
            prerelease: false,
            body: Some(format!(
                "Thông tin\r\nSHA-256 của bộ cài: `{}`\r\n",
                HASH.to_uppercase()
            )),
            assets: vec![Asset {
                browser_download_url: format!(
                    "https://github.com/huuunleashed/Musify/releases/download/windows-v{v}/{name}"
                ),
                state: "uploaded".into(),
                digest: Some(format!("sha256:{HASH}")),
                name,
                size: 3,
            }],
        }
    }

    #[test]
    fn selects_the_highest_stable_windows_version_only_if_newer() {
        let mut draft = release("2.0.0");
        draft.draft = true;
        let mut preview = release("3.0.0");
        preview.prerelease = true;
        let releases = vec![
            draft,
            preview,
            release("0.10.0"),
            release("0.9.9"),
            release("8.0.0-rc.1"),
        ];
        let package = select(releases, "0.9.9").unwrap().unwrap();
        assert_eq!(package.version, "0.10.0");
        assert!(select(vec![release("0.3.0")], "0.3.0").unwrap().is_none());
        assert!(select(vec![release("0.2.3")], "0.3.0").unwrap().is_none());
        for raw in [
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "+1.2.3",
            "3.1.0/other",
            "9.0.0.exe",
        ] {
            assert_eq!(version(raw), None);
        }
    }

    #[test]
    fn rejects_unexpected_assets_and_inconsistent_release_notes() {
        let bad = |f: fn(&mut Release)| {
            let mut r = release("1.0.0");
            f(&mut r);
            assert!(select(vec![r], "0.3.0").is_err());
        };
        bad(|r| r.assets[0].name.push_str(".cmd"));
        bad(|r| r.assets[0].browser_download_url = "https://example.org/update.exe".into());
        bad(|r| r.assets[0].size = 129 << 20);
        bad(|r| r.assets[0].digest = None);
        bad(|r| r.assets[0].digest = Some(format!("sha256:{}", "0".repeat(64))));
        bad(|r| r.body = Some("no hash".into()));
        bad(|r| r.body = Some(r.body.take().unwrap().repeat(2)));
        assert!(sha256(&"é".repeat(32)).is_none());
    }

    #[test]
    fn staged_file_must_match_in_length_and_bytes() {
        let package = select(vec![release("0.3.0")], "0.2.3").unwrap().unwrap();
        let path = std::env::temp_dir().join(format!("musify-update-{}.test", std::process::id()));
        std::fs::write(&path, b"ab").unwrap();
        assert!(super::super::verify(&package, &path).is_err());
        std::fs::write(&path, b"abd").unwrap();
        assert!(super::super::verify(&package, &path).is_err());
        std::fs::write(&path, b"abc").unwrap();
        let verified = super::super::verify(&package, &path).unwrap();
        #[cfg(windows)]
        assert!(std::fs::write(&path, b"abd").is_err());
        drop(verified);
        std::fs::remove_file(path).unwrap();
    }
}
