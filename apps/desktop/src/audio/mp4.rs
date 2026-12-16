//! The server's audio files, read fragment by fragment: `?fmt=m4a` serves YouTube's DASH audio,
//! a fragmented MP4 (ISO BMFF) with one AAC track. Its header (`ftyp`, `moov`, then a `sidx`
//! segment index) is a kilobyte or so; then about ten seconds of audio per fragment, each a
//! `moof` describing its frames and an `mdat` holding them. The server zeroes the lengths in
//! the header; the `sidx` still says where every fragment starts, in bytes and in time.
//!
//! So playback starts after the first fragment arrives, and a seek far ahead reads from the
//! fragment that holds it, by byte range, without what lies between. Everything is read
//! through [`Source::read_at`], which the player backs with HTTP range requests.
//!
//! The server's last resort, when YouTube offers a track's audio only inside its 360p video
//! (itag 18), is that video file: an unfragmented MP4 whose `moov` lists every frame of every
//! track (`stbl`), its `mdat` holding video and audio in turns, and its `moov` at either end.
//! Its audio track is AAC-LC too, so it plays from that table: the frames are where it says,
//! and a seek goes straight to the frame.

use std::collections::VecDeque;
use std::fmt;
use std::io;

/// Bytes at an offset: the file, over HTTP ranges or in memory.
pub trait Source {
    fn size(&self) -> u64;
    /// Reads up to `buf.len()` bytes at `offset`; 0 at the end.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize>;
}

impl Source for Vec<u8> {
    fn size(&self) -> u64 {
        self.len() as u64
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let start = (offset as usize).min(self.len());
        let n = buf.len().min(self.len() - start);
        buf[..n].copy_from_slice(&self[start..start + n]);
        Ok(n)
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The bytes are not the file they should be.
    Format(String),
    /// A real file this player does not play (HE-AAC, more than two channels).
    Unsupported(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "reading the audio: {e}"),
            Error::Format(why) => write!(f, "not an MP4 this player reads: {why}"),
            Error::Unsupported(why) => write!(f, "unsupported audio: {why}"),
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

fn bad<T>(why: impl Into<String>) -> Result<T, Error> {
    Err(Error::Format(why.into()))
}

/// Bounds against a corrupt length asking for a huge read.
const MAX_HEADER_BOX: u64 = 16 << 20;
const MAX_SAMPLE: u32 = 1 << 20;
const MAX_SAMPLES_PER_RUN: u32 = 1 << 20;
/// More frames than an unfragmented track's table may list: some 26 hours of AAC at 44.1 kHz.
const MAX_TABLE_SAMPLES: u32 = 1 << 22;

fn read_exact_at(src: &impl Source, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
    let mut done = 0;
    while done < buf.len() {
        let n = src.read_at(offset + done as u64, &mut buf[done..])?;
        if n == 0 {
            return Err(Error::Io(io::ErrorKind::UnexpectedEof.into()));
        }
        done += n;
    }
    Ok(())
}

/// A box in the file: its type, where it starts, where its body starts and where it ends.
#[derive(Clone, Copy, Debug)]
struct Header {
    kind: [u8; 4],
    start: u64,
    body: u64,
    end: u64,
}

/// The box at `at`, or `None` past the end of the file.
fn header_at(src: &impl Source, at: u64, file_end: u64) -> Result<Option<Header>, Error> {
    if at + 8 > file_end {
        return Ok(None);
    }
    let mut b = [0u8; 16];
    let long = at + 16 <= file_end;
    read_exact_at(src, at, &mut b[..if long { 16 } else { 8 }])?;
    let size = u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let kind = [b[4], b[5], b[6], b[7]];
    let (body, end) = match size {
        0 => (at + 8, file_end),
        1 if long => (
            at + 16,
            at.saturating_add(u64::from_be_bytes(b[8..16].try_into().unwrap_or_default())),
        ),
        1 => return bad("a large box cut short"),
        s if s < 8 => return bad("a box smaller than its header"),
        s => (at + 8, at + s),
    };
    if end < body {
        return bad("a box smaller than its header");
    }
    Ok(Some(Header {
        kind,
        start: at,
        body,
        end: end.min(file_end),
    }))
}

fn read_body(src: &impl Source, h: &Header) -> Result<Vec<u8>, Error> {
    let len = h.end - h.body;
    if len > MAX_HEADER_BOX {
        return bad(format!(
            "a {} box of {len} bytes",
            String::from_utf8_lossy(&h.kind)
        ));
    }
    let mut body = vec![0u8; len as usize];
    read_exact_at(src, h.body, &mut body)?;
    Ok(body)
}

/// Reads big-endian fields out of a box held in memory.
struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.data.len());
        let Some(end) = end else {
            return bad("a box ends early");
        };
        let s = &self.data[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn skip(&mut self, n: usize) -> Result<(), Error> {
        self.take(n).map(|_| ())
    }
    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, Error> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, Error> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Result<u64, Error> {
        let hi = u64::from(self.u32()?);
        Ok(hi << 32 | u64::from(self.u32()?))
    }
    /// A full box's version and flags.
    fn version_flags(&mut self) -> Result<(u8, u32), Error> {
        let v = self.u32()?;
        Ok(((v >> 24) as u8, v & 0x00ff_ffff))
    }
    fn rest(&mut self) -> &'a [u8] {
        let s = &self.data[self.at..];
        self.at = self.data.len();
        s
    }
}

/// A box held in memory: its type and its body.
type Child<'a> = ([u8; 4], &'a [u8]);

/// The boxes inside a box's body.
fn children(data: &[u8]) -> Result<Vec<Child<'_>>, Error> {
    let mut out = Vec::new();
    let mut r = Bytes::new(data);
    while r.data.len() - r.at >= 8 {
        let size = r.u32()? as usize;
        let kind: [u8; 4] = r.take(4)?.try_into().unwrap_or_default();
        let body_len = match size {
            0 => r.data.len() - r.at,
            1 => (r.u64()? as usize)
                .checked_sub(16)
                .ok_or(Error::Format("a box smaller than its header".into()))?,
            s => s
                .checked_sub(8)
                .ok_or(Error::Format("a box smaller than its header".into()))?,
        };
        out.push((kind, r.take(body_len)?));
    }
    Ok(out)
}

fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Result<Option<&'a [u8]>, Error> {
    Ok(children(data)?
        .into_iter()
        .find(|(k, _)| k == kind)
        .map(|(_, b)| b))
}

/// The audio track and how to decode it.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: u32,
    /// Ticks per second of the track's timestamps.
    pub timescale: u32,
    pub sample_rate: u32,
    pub channels: u16,
    /// The AAC `AudioSpecificConfig`, for the decoder.
    pub config: Vec<u8>,
    default_duration: u32,
    default_size: u32,
}

/// What an `AudioSpecificConfig` says: the object type (2 is AAC-LC), the rate and channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioConfig {
    pub object_type: u8,
    pub sample_rate: u32,
    pub channels: u16,
}

const RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

pub fn audio_config(asc: &[u8]) -> Result<AudioConfig, Error> {
    let mut bits = 0u64;
    for (i, b) in asc.iter().take(8).enumerate() {
        bits |= u64::from(*b) << (56 - 8 * i);
    }
    let mut at = 0;
    let mut read = |n: u32| {
        let v = (bits << at) >> (64 - n);
        at += n;
        v
    };
    if asc.len() < 2 {
        return bad("a short audio configuration");
    }
    let mut object_type = read(5) as u8;
    if object_type == 31 {
        object_type = 32 + read(6) as u8;
    }
    let index = read(4) as usize;
    let sample_rate = if index == 15 {
        read(24) as u32
    } else {
        *RATES
            .get(index)
            .ok_or(Error::Format("an unknown sampling rate".into()))?
    };
    let channels = read(4) as u16;
    Ok(AudioConfig {
        object_type,
        sample_rate,
        channels,
    })
}

/// A length in an MPEG-4 descriptor: seven bits a byte, high bit set while more follow.
fn descriptor_len(r: &mut Bytes) -> Result<usize, Error> {
    let mut len = 0usize;
    for _ in 0..4 {
        let b = r.u8()?;
        len = len << 7 | usize::from(b & 0x7f);
        if b & 0x80 == 0 {
            break;
        }
    }
    Ok(len)
}

/// The `AudioSpecificConfig` inside an `esds` box.
fn esds_config(esds: &[u8]) -> Result<Vec<u8>, Error> {
    let mut r = Bytes::new(esds);
    r.version_flags()?;
    while r.at < r.data.len() {
        let tag = r.u8()?;
        let len = descriptor_len(&mut r)?;
        match tag {
            // ES_Descriptor: an id, flags, and what the flags add, then more descriptors.
            0x03 => {
                r.u16()?;
                let flags = r.u8()?;
                if flags & 0x80 != 0 {
                    r.skip(2)?;
                }
                if flags & 0x40 != 0 {
                    let url = r.u8()?;
                    r.skip(usize::from(url))?;
                }
                if flags & 0x20 != 0 {
                    r.skip(2)?;
                }
            }
            // DecoderConfigDescriptor: the codec, buffer and bit rates, then the config.
            0x04 => r.skip(13)?,
            0x05 => return Ok(r.take(len)?.to_vec()),
            _ => r.skip(len)?,
        }
    }
    bad("no audio configuration in esds")
}

/// The first sound track with an `mp4a` entry, from the `moov` body, and in an unfragmented
/// file the table of its frames.
fn parse_moov(moov: &[u8]) -> Result<(Track, Option<Vec<Sample>>), Error> {
    let mut trex = Vec::new();
    let mvex = child(moov, b"mvex")?;
    if let Some(mvex) = mvex {
        for (kind, body) in children(mvex)? {
            if &kind == b"trex" {
                let mut r = Bytes::new(body);
                r.version_flags()?;
                let id = r.u32()?;
                r.u32()?;
                trex.push((id, r.u32()?, r.u32()?));
            }
        }
    }
    for (kind, trak) in children(moov)? {
        if &kind != b"trak" {
            continue;
        }
        let Some(mdia) = child(trak, b"mdia")? else {
            continue;
        };
        let Some(hdlr) = child(mdia, b"hdlr")? else {
            continue;
        };
        if hdlr.get(8..12) != Some(&b"soun"[..]) {
            continue;
        }
        let id = match child(trak, b"tkhd")? {
            Some(tkhd) => {
                let mut r = Bytes::new(tkhd);
                let (v, _) = r.version_flags()?;
                r.skip(if v == 1 { 16 } else { 8 })?;
                r.u32()?
            }
            None => continue,
        };
        let timescale = match child(mdia, b"mdhd")? {
            Some(mdhd) => {
                let mut r = Bytes::new(mdhd);
                let (v, _) = r.version_flags()?;
                r.skip(if v == 1 { 16 } else { 8 })?;
                r.u32()?
            }
            None => return bad("no mdhd"),
        };
        let stbl = child(mdia, b"minf")?
            .map(|minf| child(minf, b"stbl"))
            .transpose()?
            .flatten();
        let Some(stbl) = stbl else {
            return bad("no stbl");
        };
        let Some(stsd) = child(stbl, b"stsd")? else {
            return bad("no stsd");
        };
        let mut r = Bytes::new(stsd);
        r.version_flags()?;
        r.u32()?;
        let entries = children(r.rest())?;
        let Some((kind, entry)) = entries.first() else {
            return bad("an empty stsd");
        };
        if kind != b"mp4a" {
            return Err(Error::Unsupported(format!(
                "{} audio",
                String::from_utf8_lossy(kind)
            )));
        }
        // A sound sample entry: reserved, reference index, then a version that sets its size.
        let mut r = Bytes::new(entry);
        r.skip(8)?;
        let version = r.u16()?;
        r.skip(6)?;
        let entry_channels = r.u16()?;
        r.skip(6)?;
        let entry_rate = r.u32()? >> 16;
        r.skip(match version {
            1 => 16,
            2 => 36,
            _ => 0,
        })?;
        let mut config = None;
        for (kind, body) in children(r.rest())? {
            if &kind == b"esds" {
                config = Some(esds_config(body)?);
            } else if &kind == b"wave"
                && let Some(esds) = child(body, b"esds")?
            {
                config = Some(esds_config(esds)?);
            }
        }
        let Some(config) = config else {
            return bad("no esds");
        };
        let asc = audio_config(&config)?;
        if asc.object_type != 2 {
            return Err(Error::Unsupported(format!(
                "AAC object type {} (only AAC-LC plays)",
                asc.object_type
            )));
        }
        let channels = if asc.channels == 0 {
            entry_channels
        } else {
            asc.channels
        };
        if !(1..=2).contains(&channels) {
            return Err(Error::Unsupported(format!("{channels} channels")));
        }
        let sample_rate = if asc.sample_rate > 0 {
            asc.sample_rate
        } else {
            entry_rate
        };
        let (default_duration, default_size) = trex
            .iter()
            .find(|t| t.0 == id)
            .map_or((0, 0), |t| (t.1, t.2));
        let table = match mvex {
            Some(_) => None,
            None => Some(sample_table(stbl)?),
        };
        let track = Track {
            id,
            timescale: timescale.max(1),
            sample_rate,
            channels,
            config,
            default_duration,
            default_size,
        };
        return Ok((track, table));
    }
    Err(Error::Unsupported("no AAC track".into()))
}

/// Every frame of an unfragmented track, from its `stbl`: how long each is (`stts`), how big
/// (`stsz`), how many sit together in each chunk (`stsc`) and where each chunk starts (`stco`
/// or `co64`).
fn sample_table(stbl: &[u8]) -> Result<Vec<Sample>, Error> {
    let Some(stsz) = child(stbl, b"stsz")? else {
        return bad("no stsz");
    };
    let mut r = Bytes::new(stsz);
    r.version_flags()?;
    let uniform = r.u32()?;
    let count = r.u32()?;
    if count > MAX_TABLE_SAMPLES {
        return bad(format!("a table of {count} frames"));
    }
    let count = count as usize;
    let sizes = if uniform != 0 {
        vec![uniform; count]
    } else {
        (0..count).map(|_| r.u32()).collect::<Result<Vec<_>, _>>()?
    };

    let Some(stts) = child(stbl, b"stts")? else {
        return bad("no stts");
    };
    let mut r = Bytes::new(stts);
    r.version_flags()?;
    let mut durations = Vec::with_capacity(count);
    for _ in 0..r.u32()? {
        let (n, d) = (r.u32()? as usize, r.u32()?);
        let n = n.min(count - durations.len());
        durations.extend(std::iter::repeat_n(d, n));
    }
    if durations.len() < count {
        return bad("stts lists fewer frames than stsz");
    }

    let offsets: Vec<u64> = if let Some(stco) = child(stbl, b"stco")? {
        let mut r = Bytes::new(stco);
        r.version_flags()?;
        let n = r.u32()?.min(MAX_TABLE_SAMPLES);
        (0..n)
            .map(|_| r.u32().map(u64::from))
            .collect::<Result<_, _>>()?
    } else if let Some(co64) = child(stbl, b"co64")? {
        let mut r = Bytes::new(co64);
        r.version_flags()?;
        let n = r.u32()?.min(MAX_TABLE_SAMPLES);
        (0..n).map(|_| r.u64()).collect::<Result<_, _>>()?
    } else {
        return bad("no chunk offsets");
    };

    // `stsc`: from chunk `first` (counted from 1) on, `per` frames a chunk.
    let Some(stsc) = child(stbl, b"stsc")? else {
        return bad("no stsc");
    };
    let mut r = Bytes::new(stsc);
    r.version_flags()?;
    let runs = (0..r.u32()?)
        .map(|_| {
            let (first, per) = (r.u32()?, r.u32()?);
            r.u32()?;
            Ok((first, per))
        })
        .collect::<Result<Vec<_>, Error>>()?;

    let mut samples = Vec::with_capacity(count);
    let (mut time, mut run) = (0u64, 0);
    for (i, &chunk) in offsets.iter().enumerate() {
        let number = i as u32 + 1;
        while runs.get(run + 1).is_some_and(|r| r.0 <= number) {
            run += 1;
        }
        let Some(&(first, per)) = runs.get(run) else {
            return bad("an empty stsc");
        };
        if first > number {
            return bad("stsc starts after the first chunk");
        }
        let mut at = chunk;
        for _ in 0..per {
            let n = samples.len();
            if n == count {
                break;
            }
            let (size, duration) = (sizes[n], durations[n]);
            if size == 0 || size > MAX_SAMPLE {
                return bad(format!("a frame of {size} bytes"));
            }
            samples.push(Sample {
                offset: at,
                size,
                time,
                duration,
            });
            at += u64::from(size);
            time += u64::from(duration);
        }
    }
    if samples.len() < count {
        return bad("the chunks hold fewer frames than stsz lists");
    }
    Ok(samples)
}

/// One fragment as the `sidx` lists it: where it starts and how long it is, in bytes and in
/// the index's ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub offset: u64,
    pub size: u64,
    pub start: u64,
    pub duration: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Index {
    pub timescale: u32,
    pub segments: Vec<Segment>,
}

impl Index {
    pub fn duration(&self) -> f64 {
        let ticks: u64 = self.segments.iter().map(|s| s.duration).sum();
        ticks as f64 / f64::from(self.timescale.max(1))
    }
}

/// A `sidx` box's body; `anchor` is the first byte after the box, where its offsets count from.
fn parse_sidx(body: &[u8], anchor: u64) -> Result<Option<Index>, Error> {
    let mut r = Bytes::new(body);
    let (v, _) = r.version_flags()?;
    r.u32()?;
    let timescale = r.u32()?;
    let (earliest, first) = if v == 0 {
        (u64::from(r.u32()?), u64::from(r.u32()?))
    } else {
        (r.u64()?, r.u64()?)
    };
    r.u16()?;
    let count = r.u16()?;
    let mut segments = Vec::with_capacity(usize::from(count));
    let (mut offset, mut start) = (anchor + first, earliest);
    for _ in 0..count {
        let reference = r.u32()?;
        let duration = u64::from(r.u32()?);
        r.u32()?;
        if reference & 0x8000_0000 != 0 {
            // An index of indexes: read fragment by fragment instead.
            return Ok(None);
        }
        let size = u64::from(reference & 0x7fff_ffff);
        segments.push(Segment {
            offset,
            size,
            start,
            duration,
        });
        offset += size;
        start += duration;
    }
    Ok((timescale > 0 && !segments.is_empty()).then_some(Index {
        timescale,
        segments,
    }))
}

/// One AAC frame: where its bytes are, and when it plays in the track's ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub offset: u64,
    pub size: u32,
    pub time: u64,
    pub duration: u32,
}

/// The frames of our track in a `moof` that starts at `moof_start`. `next_time` is when the
/// previous fragment ended, for a fragment without a `tfdt`; it comes back as when this one ends.
fn parse_moof(
    moof: &[u8],
    moof_start: u64,
    track: &Track,
    next_time: &mut u64,
) -> Result<Vec<Sample>, Error> {
    let mut out = Vec::new();
    for (kind, traf) in children(moof)? {
        if &kind != b"traf" {
            continue;
        }
        let boxes = children(traf)?;
        let Some((_, tfhd)) = boxes.iter().find(|(k, _)| k == b"tfhd") else {
            return bad("a traf without tfhd");
        };
        let mut r = Bytes::new(tfhd);
        let (_, flags) = r.version_flags()?;
        if r.u32()? != track.id {
            continue;
        }
        let base = if flags & 0x01 != 0 {
            r.u64()?
        } else {
            moof_start
        };
        if flags & 0x02 != 0 {
            r.u32()?;
        }
        let duration = if flags & 0x08 != 0 {
            r.u32()?
        } else {
            track.default_duration
        };
        let size = if flags & 0x10 != 0 {
            r.u32()?
        } else {
            track.default_size
        };
        let mut time = *next_time;
        if let Some((_, tfdt)) = boxes.iter().find(|(k, _)| k == b"tfdt") {
            let mut r = Bytes::new(tfdt);
            let (v, _) = r.version_flags()?;
            time = if v == 1 {
                r.u64()?
            } else {
                u64::from(r.u32()?)
            };
        }
        let mut cursor = base;
        for (kind, trun) in &boxes {
            if kind != b"trun" {
                continue;
            }
            let mut r = Bytes::new(trun);
            let (_, flags) = r.version_flags()?;
            let count = r.u32()?;
            if count > MAX_SAMPLES_PER_RUN {
                return bad("a run of too many frames");
            }
            if flags & 0x01 != 0 {
                cursor = base.saturating_add_signed(i64::from(r.u32()? as i32));
            }
            if flags & 0x04 != 0 {
                r.u32()?;
            }
            for _ in 0..count {
                let d = if flags & 0x100 != 0 {
                    r.u32()?
                } else {
                    duration
                };
                let s = if flags & 0x200 != 0 { r.u32()? } else { size };
                if flags & 0x400 != 0 {
                    r.u32()?;
                }
                if flags & 0x800 != 0 {
                    r.u32()?;
                }
                if s == 0 || s > MAX_SAMPLE {
                    return bad(format!("a frame of {s} bytes"));
                }
                out.push(Sample {
                    offset: cursor,
                    size: s,
                    time,
                    duration: d,
                });
                cursor += u64::from(s);
                time += u64::from(d);
            }
        }
        *next_time = time;
    }
    Ok(out)
}

/// A fragment that has been read: where it is and when it starts.
#[derive(Clone, Copy, Debug)]
struct Seen {
    offset: u64,
    start: u64,
}

pub struct Demuxer<S: Source> {
    src: S,
    size: u64,
    track: Track,
    index: Option<Index>,
    /// The first fragment's offset, and the next top-level box to read.
    first: u64,
    next_box: u64,
    queue: VecDeque<Sample>,
    next_time: u64,
    seen: Vec<Seen>,
    /// An unfragmented file's frames, from its `moov`, and the next one to hand out.
    table: Option<Vec<Sample>>,
    next_sample: usize,
}

impl<S: Source> Demuxer<S> {
    /// Reads the header: everything before the first fragment, or an unfragmented file's
    /// `moov` wherever it is.
    pub fn open(src: S) -> Result<Self, Error> {
        let size = src.size();
        let (mut moov, mut index, mut first, mut at) = (None, None, None, 0);
        while let Some(h) = header_at(&src, at, size)? {
            match &h.kind {
                b"moov" => moov = Some(parse_moov(&read_body(&src, &h)?)?),
                b"sidx" if index.is_none() => index = parse_sidx(&read_body(&src, &h)?, h.end)?,
                b"moof" | b"mdat" => {
                    first.get_or_insert(h.start);
                }
                _ => {}
            }
            // A fragmented file's header is all before its first fragment. An unfragmented one
            // may keep its `moov` after the `mdat`: the boxes are passed over (their headers
            // only) until it comes.
            if moov.is_some() && first.is_some() {
                break;
            }
            at = h.end;
        }
        let Some((track, table)) = moov else {
            return bad("no moov");
        };
        let first = match (&table, first) {
            (Some(_), _) => 0,
            (None, Some(first)) => first,
            (None, None) => return Err(Error::Unsupported("no audio fragments".into())),
        };
        // A `sidx` in another timescale than the track's still says where fragments are.
        Ok(Self {
            src,
            size,
            track,
            index,
            first,
            next_box: first,
            queue: VecDeque::new(),
            next_time: 0,
            seen: Vec::new(),
            table,
            next_sample: 0,
        })
    }

    pub fn track(&self) -> &Track {
        &self.track
    }

    /// The length the index or the table adds up to, in seconds.
    pub fn duration(&self) -> Option<f64> {
        if let Some(table) = &self.table {
            let end = table.last().map_or(0, |s| s.time + u64::from(s.duration));
            return Some(end as f64 / f64::from(self.track.timescale)).filter(|d| *d > 0.0);
        }
        self.index
            .as_ref()
            .map(Index::duration)
            .filter(|d| *d > 0.0)
    }

    /// Where reading has got to in the file: the next fragment, or the next frame's bytes.
    #[cfg(test)]
    pub fn position(&self) -> u64 {
        if let Some(table) = &self.table {
            return table.get(self.next_sample).map_or(self.size, |s| s.offset);
        }
        self.queue.front().map_or(self.next_box, |s| s.offset)
    }

    /// The next frame, its bytes in `buf`; `None` at the end of the file.
    pub fn next(&mut self, buf: &mut Vec<u8>) -> Result<Option<Sample>, Error> {
        if let Some(table) = &self.table {
            let Some(s) = table.get(self.next_sample).copied() else {
                return Ok(None);
            };
            self.next_sample += 1;
            buf.resize(s.size as usize, 0);
            read_exact_at(&self.src, s.offset, buf)?;
            return Ok(Some(s));
        }
        while self.queue.is_empty() {
            if !self.read_fragment()? {
                return Ok(None);
            }
        }
        let Some(s) = self.queue.pop_front() else {
            return Ok(None);
        };
        buf.resize(s.size as usize, 0);
        read_exact_at(&self.src, s.offset, buf)?;
        Ok(Some(s))
    }

    /// Reads the next `moof` and queues its frames; false at the end of the file.
    fn read_fragment(&mut self) -> Result<bool, Error> {
        loop {
            let Some(h) = header_at(&self.src, self.next_box, self.size)? else {
                return Ok(false);
            };
            self.next_box = h.end;
            if &h.kind != b"moof" {
                continue;
            }
            let start = self.next_time;
            let samples = parse_moof(
                &read_body(&self.src, &h)?,
                h.start,
                &self.track,
                &mut self.next_time,
            )?;
            let start = samples.first().map_or(start, |s| s.time);
            if let Err(i) = self.seen.binary_search_by_key(&h.start, |s| s.offset) {
                self.seen.insert(
                    i,
                    Seen {
                        offset: h.start,
                        start,
                    },
                );
            }
            self.queue.extend(samples);
            return Ok(true);
        }
    }

    /// Goes to the fragment holding `seconds` and returns where its first frame plays, in the
    /// track's ticks. Frames before `seconds` come out too: the caller drops them.
    pub fn seek(&mut self, seconds: f64) -> Result<u64, Error> {
        let ticks = |s: f64, scale: u32| (s.max(0.0) * f64::from(scale)) as u64;
        self.queue.clear();
        if let Some(table) = &self.table {
            // Two frames early: the decoder starts each frame from the one before it, so the
            // frame that holds `seconds` comes out whole.
            let target = ticks(seconds, self.track.timescale);
            let holding = table.partition_point(|s| s.time + u64::from(s.duration) <= target);
            self.next_sample = holding.saturating_sub(2);
            return Ok(table.get(self.next_sample).map_or_else(
                || table.last().map_or(0, |s| s.time + u64::from(s.duration)),
                |s| s.time,
            ));
        }
        if let Some(index) = &self.index {
            let target = ticks(seconds, index.timescale);
            let i = index
                .segments
                .partition_point(|s| s.start <= target)
                .saturating_sub(1);
            let seg = index.segments[i];
            self.next_box = seg.offset;
            self.next_time =
                seg.start * u64::from(self.track.timescale) / u64::from(index.timescale);
            return Ok(self.next_time);
        }
        // No index: from the last fragment read that starts at or before the target, read
        // fragment headers on until one holds it.
        let target = ticks(seconds, self.track.timescale);
        let from = self.seen.iter().rev().find(|s| s.start <= target).copied();
        match from {
            Some(s) => {
                self.next_box = s.offset;
                self.next_time = s.start;
            }
            None => {
                self.next_box = self.first;
                self.next_time = 0;
            }
        }
        loop {
            let at = self.next_box;
            if !self.read_fragment()? {
                return Ok(self.next_time);
            }
            if self.next_time > target {
                return Ok(self.queue.front().map_or(self.next_time, |s| s.time));
            }
            // Not this one: leave its frames unread.
            self.queue.clear();
            debug_assert!(self.next_box > at);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    fn full(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
        let mut b = ((u32::from(version) << 24) | flags).to_be_bytes().to_vec();
        b.extend_from_slice(body);
        boxed(kind, &b)
    }

    fn cat(parts: &[Vec<u8>]) -> Vec<u8> {
        parts.concat()
    }

    /// AAC-LC, 44.1 kHz, stereo: `12 10`, as YouTube's files carry it.
    pub const ASC: [u8; 2] = [0x12, 0x10];

    /// An AAC track's `stsd`.
    fn stsd(asc: &[u8]) -> Vec<u8> {
        let mut esds = vec![0x03, 0x19, 0x00, 0x01, 0x00, 0x04, 0x11, 0x40, 0x15];
        esds.extend_from_slice(&[0; 11]);
        esds.extend_from_slice(&[0x05, asc.len() as u8]);
        esds.extend_from_slice(asc);
        esds.extend_from_slice(&[0x06, 0x01, 0x02]);
        let mut mp4a = vec![0; 6];
        mp4a.extend_from_slice(&1u16.to_be_bytes());
        mp4a.extend_from_slice(&[0; 8]);
        mp4a.extend_from_slice(&2u16.to_be_bytes());
        mp4a.extend_from_slice(&16u16.to_be_bytes());
        mp4a.extend_from_slice(&[0; 4]);
        mp4a.extend_from_slice(&(44_100u32 << 16).to_be_bytes());
        mp4a.extend(full(b"esds", 0, 0, &esds));
        let mut stsd = 1u32.to_be_bytes().to_vec();
        stsd.extend(boxed(b"mp4a", &mp4a));
        full(b"stsd", 0, 0, &stsd)
    }

    /// A `trak` of `handler` (`soun`, `vide`) whose `stbl` holds `stbl`.
    fn trak(id: u32, timescale: u32, handler: &[u8; 4], stbl: &[Vec<u8>]) -> Vec<u8> {
        let mut tkhd = vec![0; 8];
        tkhd.extend_from_slice(&id.to_be_bytes());
        tkhd.extend_from_slice(&[0; 72]);
        let mut mdhd = vec![0; 8];
        mdhd.extend_from_slice(&timescale.to_be_bytes());
        mdhd.extend_from_slice(&[0; 8]);
        let mut hdlr = vec![0; 4];
        hdlr.extend_from_slice(handler);
        hdlr.extend_from_slice(&[0; 13]);
        boxed(
            b"trak",
            &cat(&[
                full(b"tkhd", 0, 3, &tkhd),
                boxed(
                    b"mdia",
                    &cat(&[
                        full(b"mdhd", 0, 0, &mdhd),
                        full(b"hdlr", 0, 0, &hdlr),
                        boxed(b"minf", &boxed(b"stbl", &stbl.concat())),
                    ]),
                ),
            ]),
        )
    }

    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    fn init(timescale: u32, asc: &[u8]) -> Vec<u8> {
        let trak = trak(1, timescale, b"soun", &[stsd(asc)]);
        let trex: Vec<u8> = [1u32, 1, 0, 0, 0]
            .iter()
            .flat_map(|v| v.to_be_bytes())
            .collect();
        let moov = boxed(
            b"moov",
            &cat(&[
                full(b"mvhd", 0, 0, &[0; 96]),
                boxed(b"mvex", &full(b"trex", 0, 0, &trex)),
                trak,
            ]),
        );
        cat(&[boxed(b"ftyp", b"dash\0\0\0\0iso6mp41"), moov])
    }

    /// One fragment of `count` frames of 1024 ticks starting at `time`, each frame's bytes
    /// filled with its own number, as YouTube writes them (`tfhd` 0x2002a, `trun` 0x201).
    fn fragment(time: u64, first_frame: u32, count: u32) -> Vec<u8> {
        let sizes: Vec<u32> = (0..count).map(|i| 3 + (first_frame + i) % 5).collect();
        let mut tfhd = 1u32.to_be_bytes().to_vec();
        tfhd.extend_from_slice(&1u32.to_be_bytes());
        tfhd.extend_from_slice(&1024u32.to_be_bytes());
        tfhd.extend_from_slice(&0u32.to_be_bytes());
        let tfdt = full(b"tfdt", 1, 0, &time.to_be_bytes());
        let trun_len = 8 + 12 + 4 * count as usize;
        let moof_len = 8 + 16 + 8 + (8 + 4 + tfhd.len()) + tfdt.len() + trun_len;
        let mut trun = count.to_be_bytes().to_vec();
        trun.extend_from_slice(&((moof_len + 8) as u32).to_be_bytes());
        for s in &sizes {
            trun.extend_from_slice(&s.to_be_bytes());
        }
        let traf = boxed(
            b"traf",
            &cat(&[
                full(b"tfhd", 0, 0x2002a, &tfhd),
                tfdt,
                full(b"trun", 0, 0x201, &trun),
            ]),
        );
        let moof = boxed(
            b"moof",
            &cat(&[full(b"mfhd", 0, 0, &first_frame.to_be_bytes()), traf]),
        );
        assert_eq!(moof.len(), moof_len);
        let data: Vec<u8> = sizes
            .iter()
            .enumerate()
            .flat_map(|(i, s)| vec![(first_frame as usize + i) as u8; *s as usize])
            .collect();
        cat(&[moof, boxed(b"mdat", &data)])
    }

    fn sidx(timescale: u32, fragments: &[Vec<u8>], durations: &[u32]) -> Vec<u8> {
        let mut b = 1u32.to_be_bytes().to_vec();
        b.extend_from_slice(&timescale.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes());
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&(fragments.len() as u16).to_be_bytes());
        for (f, d) in fragments.iter().zip(durations) {
            b.extend_from_slice(&(f.len() as u32).to_be_bytes());
            b.extend_from_slice(&d.to_be_bytes());
            b.extend_from_slice(&0x9000_0000u32.to_be_bytes());
        }
        full(b"sidx", 0, 0, &b)
    }

    /// A file of `fragments` fragments of 10 frames each, with or without its index.
    pub fn file(fragments: u32, with_index: bool) -> Vec<u8> {
        let frags: Vec<Vec<u8>> = (0..fragments)
            .map(|i| fragment(u64::from(i) * 10_240, i * 10, 10))
            .collect();
        let mut out = init(44_100, &ASC);
        if with_index {
            out.extend(sidx(44_100, &frags, &vec![10_240; frags.len()]));
        }
        out.extend(frags.concat());
        out
    }

    /// The 360p video's shape: a video track, then an AAC track of 26 frames of 1024 ticks
    /// (each frame's bytes its own number) in five chunks of 4, 4, 6, 6 and 6 (two `stsc`
    /// runs), each chunk after one of video; the `moov` before or after the `mdat`.
    pub fn unfragmented(moov_first: bool) -> Vec<u8> {
        let per = [4usize, 4, 6, 6, 6];
        let sizes: Vec<u32> = (0..26).map(|i| 3 + i % 5).collect();
        let ftyp = boxed(b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41");
        let moov = |offsets: &[u32]| {
            let mut stsz = words(&[0, sizes.len() as u32]);
            stsz.extend(words(&sizes));
            let mut stco = words(&[offsets.len() as u32]);
            stco.extend(words(offsets));
            let audio = [
                stsd(&ASC),
                full(b"stts", 0, 0, &words(&[1, 26, 1024])),
                full(b"stsc", 0, 0, &words(&[2, 1, 4, 1, 3, 6, 1])),
                full(b"stsz", 0, 0, &stsz),
                full(b"stco", 0, 0, &stco),
            ];
            boxed(
                b"moov",
                &cat(&[
                    full(b"mvhd", 0, 0, &[0; 96]),
                    trak(1, 90_000, b"vide", &[full(b"stsd", 0, 0, &words(&[0]))]),
                    trak(2, 44_100, b"soun", &audio),
                ]),
            )
        };
        let before = ftyp.len() + if moov_first { moov(&[0; 5]).len() } else { 0 } + 8;
        let (mut data, mut offsets, mut frame) = (Vec::new(), Vec::new(), 0usize);
        for n in per {
            data.extend([0xee; 7]);
            offsets.push((before + data.len()) as u32);
            for _ in 0..n {
                data.extend(vec![frame as u8; sizes[frame] as usize]);
                frame += 1;
            }
        }
        let mdat = boxed(b"mdat", &data);
        if moov_first {
            cat(&[ftyp, moov(&offsets), mdat])
        } else {
            cat(&[ftyp, mdat, moov(&offsets)])
        }
    }

    fn all(d: &mut Demuxer<Vec<u8>>) -> Vec<(u64, Vec<u8>)> {
        let mut buf = Vec::new();
        let mut out = Vec::new();
        while let Some(s) = d.next(&mut buf).expect("reads") {
            out.push((s.time, buf.clone()));
        }
        out
    }

    #[test]
    fn reads_the_track_from_the_header() {
        let d = Demuxer::open(file(3, true)).expect("opens");
        let t = d.track();
        assert_eq!(
            (t.id, t.timescale, t.sample_rate, t.channels),
            (1, 44_100, 44_100, 2)
        );
        assert_eq!(t.config, ASC);
        let length = d.duration().expect("indexed");
        assert!((length - 3.0 * 10_240.0 / 44_100.0).abs() < 1e-9);
    }

    #[test]
    fn hands_out_every_frame_in_order_with_its_time_and_bytes() {
        let mut d = Demuxer::open(file(3, true)).expect("opens");
        let frames = all(&mut d);
        assert_eq!(frames.len(), 30);
        for (i, (time, bytes)) in frames.iter().enumerate() {
            assert_eq!(*time, i as u64 * 1024);
            assert_eq!(bytes.len(), 3 + i % 5);
            assert!(bytes.iter().all(|b| *b == i as u8));
        }
    }

    #[test]
    fn a_seek_goes_straight_to_the_fragment_the_index_names() {
        let mut d = Demuxer::open(file(5, true)).expect("opens");
        // 0.6 s is tick 26460, in the third fragment (20480..30720).
        assert_eq!(d.seek(0.6).expect("seeks"), 20_480);
        let mut buf = Vec::new();
        let s = d.next(&mut buf).expect("reads").expect("a frame");
        assert_eq!((s.time, buf[0]), (20_480, 20));
        // Back to the start, and past the end lands in the last fragment.
        assert_eq!(d.seek(0.0).expect("seeks"), 0);
        assert_eq!(d.seek(99.0).expect("seeks"), 40_960);
    }

    #[test]
    fn a_seek_reads_only_the_fragment_it_lands_in() {
        // Count the bytes read: a far seek must not read the fragments it skips.
        struct Counting(Vec<u8>, std::cell::Cell<u64>);
        impl Source for Counting {
            fn size(&self) -> u64 {
                self.0.size()
            }
            fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
                let n = self.0.read_at(offset, buf)?;
                self.1.set(self.1.get() + n as u64);
                Ok(n)
            }
        }
        let bytes = file(40, true);
        let total = bytes.len() as u64;
        let mut d = Demuxer::open(Counting(bytes, 0.into())).expect("opens");
        d.seek(9.0).expect("seeks");
        let mut buf = Vec::new();
        for _ in 0..10 {
            d.next(&mut buf).expect("reads");
        }
        assert!(
            d.src.1.get() < total / 4,
            "read {} of {total}",
            d.src.1.get()
        );
    }

    #[test]
    fn without_an_index_it_reads_on_fragment_by_fragment() {
        let mut d = Demuxer::open(file(5, false)).expect("opens");
        assert_eq!(d.duration(), None);
        assert_eq!(d.seek(0.6).expect("seeks"), 20_480);
        let mut buf = Vec::new();
        assert_eq!(
            d.next(&mut buf).expect("reads").map(|s| s.time),
            Some(20_480)
        );
        // Back, to a fragment already read.
        assert_eq!(d.seek(0.3).expect("seeks"), 10_240);
        assert_eq!(all(&mut d).len(), 40);
    }

    #[test]
    fn says_why_it_cannot_play_a_file() {
        let he_aac = [0x2b, 0x92, 0x08, 0x00];
        let mut other = init(44_100, &he_aac);
        other.extend(fragment(0, 0, 2));
        assert!(matches!(Demuxer::open(other), Err(Error::Unsupported(_))));
        assert!(matches!(
            Demuxer::open(b"not an mp4 at all".to_vec()),
            Err(Error::Format(_))
        ));
        let cut = file(2, true)[..300].to_vec();
        assert!(Demuxer::open(cut).is_err());
    }

    #[test]
    fn an_unfragmented_file_plays_from_its_table_with_the_moov_at_either_end() {
        for moov_first in [true, false] {
            let mut d = Demuxer::open(unfragmented(moov_first)).expect("opens");
            let t = d.track();
            assert_eq!((t.id, t.timescale, t.channels), (2, 44_100, 2));
            let length = d.duration().expect("from the table");
            assert!((length - 26.0 * 1024.0 / 44_100.0).abs() < 1e-9);
            let frames = all(&mut d);
            assert_eq!(frames.len(), 26, "moov first: {moov_first}");
            for (i, (time, bytes)) in frames.iter().enumerate() {
                assert_eq!(*time, i as u64 * 1024);
                assert_eq!(bytes.len(), 3 + i % 5);
                assert!(bytes.iter().all(|b| *b == i as u8), "frame {i}: {bytes:?}");
            }
        }
    }

    #[test]
    fn a_seek_in_the_table_starts_two_frames_before_the_one_that_holds_it() {
        let mut d = Demuxer::open(unfragmented(true)).expect("opens");
        // 0.3 s is tick 13230, in frame 12 (12288..13312).
        assert_eq!(d.seek(0.3).expect("seeks"), 10_240);
        let mut buf = Vec::new();
        let s = d.next(&mut buf).expect("reads").expect("a frame");
        assert_eq!((s.time, buf[0]), (10_240, 10));
        let next = d.table.as_ref().expect("a table")[11].offset;
        assert_eq!(d.position(), next);
        assert_eq!(d.seek(0.0).expect("seeks"), 0);
        // Past the end: the last two frames, then the end.
        assert_eq!(d.seek(99.0).expect("seeks"), 24 * 1024);
        assert_eq!(all(&mut d).len(), 2);
    }

    #[test]
    fn a_damaged_table_is_refused() {
        let whole = unfragmented(false);
        assert!(Demuxer::open(whole[..whole.len() - 20].to_vec()).is_err());
    }

    #[test]
    fn reads_an_audio_specific_config() {
        let c = audio_config(&ASC).expect("parses");
        assert_eq!((c.object_type, c.sample_rate, c.channels), (2, 44_100, 2));
        let c = audio_config(&[0x11, 0x88]).expect("parses");
        assert_eq!((c.object_type, c.sample_rate, c.channels), (2, 48_000, 1));
    }
}
