//! AAC-LC frames to samples, with symphonia's decoder (pure Rust). Always stereo out: a mono
//! track plays on both sides, as a browser plays it.

use symphonia_codec_aac::AacDecoder;
use symphonia_core::audio::SampleBuffer;
use symphonia_core::codecs::{CODEC_TYPE_AAC, CodecParameters, Decoder, DecoderOptions};
use symphonia_core::formats::Packet;

/// The channels the player always plays.
pub const CHANNELS: usize = 2;

pub struct Aac {
    decoder: AacDecoder,
    buf: Option<SampleBuffer<f32>>,
    out: Vec<f32>,
}

impl Aac {
    /// A decoder for the track's `AudioSpecificConfig`.
    pub fn new(config: &[u8]) -> Result<Self, String> {
        let mut params = CodecParameters::new();
        params
            .for_codec(CODEC_TYPE_AAC)
            .with_extra_data(config.to_vec().into_boxed_slice());
        let decoder =
            AacDecoder::try_new(&params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
        Ok(Self {
            decoder,
            buf: None,
            out: Vec::new(),
        })
    }

    /// One frame's samples, interleaved stereo.
    pub fn decode(&mut self, frame: &[u8]) -> Result<&[f32], String> {
        let decoded = self
            .decoder
            .decode(&Packet::new_from_slice(0, 0, 1024, frame))
            .map_err(|e| e.to_string())?;
        let spec = *decoded.spec();
        let frames = decoded.frames();
        let channels = spec.channels.count();
        let buf = match &mut self.buf {
            Some(b) if b.capacity() >= frames * channels => b,
            slot => slot.insert(SampleBuffer::new(frames as u64, spec)),
        };
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();
        self.out.clear();
        match channels {
            1 => self.out.extend(samples.iter().flat_map(|s| [*s, *s])),
            _ => self.out.extend(
                samples
                    .chunks(channels)
                    .flat_map(|f| [f[0], f.get(1).copied().unwrap_or(f[0])]),
            ),
        }
        Ok(&self.out)
    }

    /// Forgets the previous frame before a jump in the music (a seek).
    pub fn reset(&mut self) {
        self.decoder.reset();
    }
}
