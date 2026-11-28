//! Header fix for fragmented MP4 audio (YouTube DASH, `ftyp dash`).
//!
//! These files state the track's duration twice: in the `moov` headers
//! (`mvhd`, `tkhd`, `mdhd`, `mehd`, `elst`) and again through the fragment index
//! (`sidx`). Apple's media stack adds the two, so a three-minute track shows as
//! six and the seek bar is wrong for the whole play. Zeroing the header
//! durations leaves only the index, which every player reads correctly.
//!
//! The guards are part of the fix: without a valid `sidx` the header durations
//! are the only ones there are, and zeroing them makes iOS cut the track short.
//! The web app carries the same fix for downloaded files
//! (`apps/web/src/downloads/mp4.ts`); keep the two in step.

/// Everything this touches sits in the first boxes of the file.
pub const SCAN_LIMIT: usize = 64 * 1024;

struct Mp4Box {
    kind: [u8; 4],
    payload: usize,
    end: usize,
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes(slice.try_into().ok()?))
}

fn u64_at(bytes: &[u8], offset: usize) -> Option<u64> {
    let slice = bytes.get(offset..offset.checked_add(8)?)?;
    Some(u64::from_be_bytes(slice.try_into().ok()?))
}

/// The box starting at `offset`, if its header fits before `limit`.
fn read_box(bytes: &[u8], offset: usize, limit: usize) -> Option<Mp4Box> {
    if offset.checked_add(8)? > limit {
        return None;
    }
    let declared = u64::from(u32_at(bytes, offset)?);
    let kind: [u8; 4] = bytes.get(offset + 4..offset + 8)?.try_into().ok()?;
    let (size, header) = match declared {
        // A 64-bit size follows the type.
        1 => {
            if offset.checked_add(16)? > limit {
                return None;
            }
            (u64_at(bytes, offset + 8)?, 16)
        }
        // "To the end of the file."
        0 => ((limit - offset) as u64, 8),
        size => (size, 8),
    };
    let size = usize::try_from(size).ok()?;
    if size < header {
        return None;
    }
    Some(Mp4Box {
        kind,
        payload: offset + header,
        end: offset.checked_add(size)?,
    })
}

/// Does this `sidx` actually index fragments? An empty one cannot stand in for the header.
fn indexes_fragments(bytes: &[u8], sidx: &Mp4Box) -> bool {
    let p = sidx.payload;
    if p + 24 > sidx.end {
        return false;
    }
    let (Some(&version), Some(timescale)) = (bytes.get(p), u32_at(bytes, p + 8)) else {
        return false;
    };
    let count_at = p + 12 + if version == 1 { 16 } else { 8 } + 2;
    if timescale == 0 || count_at + 2 > sidx.end {
        return false;
    }
    let Some(references) = bytes
        .get(count_at..count_at + 2)
        .map(|pair| usize::from(u16::from_be_bytes([pair[0], pair[1]])))
    else {
        return false;
    };
    references > 0 && count_at + 2 + references * 12 <= sidx.end
}

#[derive(Default)]
struct Found {
    fragmented: bool,
    sample_table: bool,
    /// Byte ranges to zero: (offset, width).
    zero: Vec<(usize, usize)>,
}

impl Found {
    /// Marks a 32- or 64-bit duration for zeroing, unless it is zero already.
    fn clear(&mut self, bytes: &[u8], offset: usize, width: usize) {
        let set = if width == 4 {
            u32_at(bytes, offset).is_some_and(|value| value != 0)
        } else {
            u64_at(bytes, offset).is_some_and(|value| value != 0)
        };
        if set {
            self.zero.push((offset, width));
        }
    }
}

/// A duration field that follows a timescale, in the two layouts the format allows.
fn timed(bytes: &[u8], payload: usize, end: usize, found: &mut Found) {
    match bytes.get(payload) {
        Some(0) if payload + 20 <= end => found.clear(bytes, payload + 16, 4),
        Some(1) if payload + 32 <= end => found.clear(bytes, payload + 24, 8),
        _ => {}
    }
}

fn scan(bytes: &[u8], start: usize, end: usize, parent: &[u8; 4], found: &mut Found) {
    let mut offset = start;
    while offset + 8 <= end {
        let Some(item) = read_box(bytes, offset, end) else {
            break;
        };
        if item.end > end {
            break;
        }
        let p = item.payload;
        let version = bytes.get(p).copied();
        match (&item.kind, parent) {
            (b"mvex", b"moov") => {
                found.fragmented = true;
                scan(bytes, p, item.end, b"mvex", found);
            }
            (b"mehd", b"mvex") => match version {
                Some(0) if p + 8 <= item.end => found.clear(bytes, p + 4, 4),
                Some(1) if p + 12 <= item.end => found.clear(bytes, p + 4, 8),
                _ => {}
            },
            (b"mvhd", b"moov") | (b"mdhd", b"mdia") => timed(bytes, p, item.end, found),
            (b"tkhd", b"trak") => match version {
                Some(0) if p + 24 <= item.end => found.clear(bytes, p + 20, 4),
                Some(1) if p + 36 <= item.end => found.clear(bytes, p + 28, 8),
                _ => {}
            },
            // Only the simple case: a single edit that starts at or after zero.
            (b"elst", b"edts") if p + 8 <= item.end && u32_at(bytes, p + 4) == Some(1) => {
                match version {
                    Some(0) if p + 20 <= item.end => {
                        let segment = u32_at(bytes, p + 8).unwrap_or(0);
                        let media_time = u32_at(bytes, p + 12).unwrap_or(0).cast_signed();
                        if segment > 0 && media_time >= 0 {
                            found.zero.push((p + 8, 4));
                        }
                    }
                    Some(1) if p + 28 <= item.end => {
                        let segment = u64_at(bytes, p + 8).unwrap_or(0);
                        let media_time_high = u32_at(bytes, p + 16).unwrap_or(0).cast_signed();
                        if segment > 0 && media_time_high >= 0 {
                            found.zero.push((p + 8, 8));
                        }
                    }
                    _ => {}
                }
            }
            (b"stsz", b"stbl") => {
                if p + 12 <= item.end && u32_at(bytes, p + 8).is_some_and(|count| count > 0) {
                    found.sample_table = true;
                }
            }
            (b"stts", b"stbl") => {
                if p + 8 <= item.end && u32_at(bytes, p + 4).is_some_and(|count| count > 0) {
                    found.sample_table = true;
                }
            }
            (b"trak" | b"edts" | b"mdia" | b"minf" | b"stbl", _) => {
                scan(bytes, p, item.end, &item.kind, found);
            }
            _ => {}
        }
        offset = item.end;
    }
}

/// Patches the opening bytes of an MP4 in place and says whether anything changed.
///
/// Safe to call on anything: files that are not fragmented MP4, or lack what the
/// fix relies on, are left alone.
pub fn patch_fragmented_mp4(bytes: &mut [u8]) -> bool {
    if bytes.len() < 32 {
        return false;
    }
    if !matches!(&bytes[4..8], b"ftyp" | b"moov" | b"free" | b"wide") {
        return false;
    }

    // Top level: find `moov` and a usable `sidx` before the media data begins.
    let mut moov = None;
    let mut indexed = false;
    let limit = bytes.len().min(SCAN_LIMIT);
    let mut offset = 0;
    while offset + 8 <= limit {
        let Some(item) = read_box(bytes, offset, bytes.len()) else {
            break;
        };
        let whole = item.end <= bytes.len();
        match &item.kind {
            b"moov" if whole => moov = Some((item.payload, item.end)),
            b"sidx" if whole => indexed |= indexes_fragments(bytes, &item),
            b"moof" | b"mdat" => break,
            _ if !whole => break,
            _ => {}
        }
        offset = item.end;
    }
    let Some((moov_start, moov_end)) = moov else {
        return false;
    };

    let mut found = Found::default();
    scan(bytes, moov_start, moov_end, b"moov", &mut found);

    // Not fragmented, samples described in the header, or nothing to index the
    // fragments: the header durations are needed as they are.
    if !found.fragmented || found.sample_table || !indexed || found.zero.is_empty() {
        return false;
    }
    for (offset, width) in found.zero {
        bytes[offset..offset + width].fill(0);
    }
    true
}

/// Synthetic files for this module's tests and for the cache's.
#[cfg(test)]
pub mod tests_support {
    // A tiny MP4 writer: just enough boxes to look like YouTube's DASH audio.
    pub fn make_box(kind: &[u8; 4], payloads: &[&[u8]]) -> Vec<u8> {
        let size = 8 + payloads.iter().map(|payload| payload.len()).sum::<usize>();
        let mut bytes = Vec::with_capacity(size);
        bytes.extend_from_slice(&u32::try_from(size).unwrap().to_be_bytes());
        bytes.extend_from_slice(kind);
        for payload in payloads {
            bytes.extend_from_slice(payload);
        }
        bytes
    }

    pub fn fields(length: usize, values: &[(usize, u32)]) -> Vec<u8> {
        let mut bytes = vec![0; length];
        for (offset, value) in values {
            bytes[*offset..*offset + 4].copy_from_slice(&value.to_be_bytes());
        }
        bytes
    }

    fn timed_header(kind: &[u8; 4], timescale: u32, duration: u32) -> Vec<u8> {
        make_box(kind, &[&fields(100, &[(12, timescale), (16, duration)])])
    }

    fn sidx(timescale: u32, references: u16) -> Vec<u8> {
        let mut payload = fields(36, &[(4, 1), (8, timescale), (24, 1024), (28, 180_000)]);
        payload[22..24].copy_from_slice(&references.to_be_bytes());
        make_box(b"sidx", &[&payload])
    }

    pub struct Options {
        pub fragmented: bool,
        pub references: Option<u16>,
        pub samples: bool,
    }

    pub const USUAL: Options = Options {
        fragmented: true,
        references: Some(1),
        samples: false,
    };

    /// `ftyp`, a `moov` claiming 180 s, optionally the fragment index, then media data.
    pub fn file(options: &Options) -> Vec<u8> {
        let mdhd = timed_header(b"mdhd", 44_100, 180 * 44_100);
        let sample_table = make_box(
            b"minf",
            &[&make_box(
                b"stbl",
                &[&make_box(b"stts", &[&fields(16, &[(4, 1)])])],
            )],
        );
        let media = if options.samples {
            make_box(b"mdia", &[&mdhd, &sample_table])
        } else {
            make_box(b"mdia", &[&mdhd])
        };
        let trak = make_box(
            b"trak",
            &[&make_box(b"tkhd", &[&fields(84, &[(20, 180_000)])]), &media],
        );
        let mvhd = timed_header(b"mvhd", 1000, 180_000);
        let mvex = make_box(
            b"mvex",
            &[&make_box(b"mehd", &[&fields(8, &[(4, 180_000)])])],
        );
        let moov = if options.fragmented {
            make_box(b"moov", &[&mvhd, &trak, &mvex])
        } else {
            make_box(b"moov", &[&mvhd, &trak])
        };

        let mut bytes = make_box(b"ftyp", &[b"dash\0\0\0\0iso6mp41"]);
        bytes.extend(moov);
        if let Some(references) = options.references {
            bytes.extend(sidx(1000, references));
        }
        bytes.extend(make_box(b"moof", &[&[0; 16]]));
        bytes.extend(make_box(b"mdat", &[&[7; 64]]));
        bytes
    }

    /// A file the fix applies to.
    pub fn fragmented_file() -> Vec<u8> {
        file(&USUAL)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        tests_support::{Options, USUAL, file},
        *,
    };

    /// A 32-bit field of the first box of `kind` found anywhere in the file.
    fn field(bytes: &[u8], kind: &[u8; 4], payload_offset: usize) -> u32 {
        let at = bytes
            .windows(4)
            .position(|window| window == kind)
            .expect("box present");
        u32_at(bytes, at + 4 + payload_offset).unwrap()
    }

    #[test]
    fn zeroes_every_header_duration_of_an_indexed_fragmented_file() {
        let mut bytes = file(&USUAL);
        assert!(patch_fragmented_mp4(&mut bytes));
        assert_eq!(field(&bytes, b"mvhd", 16), 0);
        assert_eq!(field(&bytes, b"tkhd", 20), 0);
        assert_eq!(field(&bytes, b"mdhd", 16), 0);
        assert_eq!(field(&bytes, b"mehd", 4), 0);
        // Timescales are what the index is read against; they must survive.
        assert_eq!(field(&bytes, b"mvhd", 12), 1000);
        assert_eq!(field(&bytes, b"mdhd", 12), 44_100);
    }

    #[test]
    fn has_nothing_left_to_do_the_second_time() {
        let mut bytes = file(&USUAL);
        assert!(patch_fragmented_mp4(&mut bytes));
        assert!(!patch_fragmented_mp4(&mut bytes));
    }

    #[test]
    fn leaves_the_audio_after_the_headers_untouched() {
        let mut bytes = file(&USUAL);
        let media = bytes[bytes.len() - 64..].to_vec();
        patch_fragmented_mp4(&mut bytes);
        assert_eq!(&bytes[bytes.len() - 64..], media.as_slice());
    }

    // Each of these would make iOS cut the track short if the headers were zeroed.
    #[test]
    fn does_not_touch_a_file_without_a_fragment_index() {
        let mut bytes = file(&Options {
            references: None,
            ..USUAL
        });
        let before = bytes.clone();
        assert!(!patch_fragmented_mp4(&mut bytes));
        assert_eq!(bytes, before);
    }

    #[test]
    fn does_not_trust_an_index_that_lists_no_fragments() {
        let mut bytes = file(&Options {
            references: Some(0),
            ..USUAL
        });
        assert!(!patch_fragmented_mp4(&mut bytes));
        assert_eq!(field(&bytes, b"mvhd", 16), 180_000);
    }

    #[test]
    fn does_not_touch_a_file_that_is_not_fragmented() {
        let mut bytes = file(&Options {
            fragmented: false,
            ..USUAL
        });
        assert!(!patch_fragmented_mp4(&mut bytes));
        assert_eq!(field(&bytes, b"mvhd", 16), 180_000);
    }

    #[test]
    fn does_not_touch_a_file_whose_header_describes_its_own_samples() {
        let mut bytes = file(&Options {
            samples: true,
            ..USUAL
        });
        assert!(!patch_fragmented_mp4(&mut bytes));
        assert_eq!(field(&bytes, b"mdhd", 16), 180 * 44_100);
    }

    #[test]
    fn ignores_what_is_not_an_mp4() {
        let mut webm = vec![0x1a; 64];
        assert!(!patch_fragmented_mp4(&mut webm));
        assert!(!patch_fragmented_mp4(&mut [0; 8]));
    }

    #[test]
    fn survives_a_file_cut_off_in_the_middle_of_its_header() {
        let mut bytes = file(&USUAL);
        bytes.truncate(70);
        assert!(!patch_fragmented_mp4(&mut bytes));
    }
}
