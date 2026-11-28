import { describe, expect, it } from 'vitest';
import { patchFragmentedMp4, patchMp4Blob } from './mp4';

// --- A tiny MP4 writer: just enough boxes to look like YouTube's DASH audio ----------

function box(type: string, ...payloads: Uint8Array[]): Uint8Array {
  const size = 8 + payloads.reduce((sum, payload) => sum + payload.byteLength, 0);
  const bytes = new Uint8Array(size);
  const view = new DataView(bytes.buffer);
  view.setUint32(0, size);
  for (let index = 0; index < 4; index += 1) bytes[4 + index] = type.charCodeAt(index);
  let offset = 8;
  for (const payload of payloads) {
    bytes.set(payload, offset);
    offset += payload.byteLength;
  }
  return bytes;
}

function fields(length: number, write: (view: DataView) => void): Uint8Array {
  const bytes = new Uint8Array(length);
  write(new DataView(bytes.buffer));
  return bytes;
}

const ftyp = () => box('ftyp', new TextEncoder().encode('dash\0\0\0\0iso6mp41'));

/** Version 0 `mvhd`/`mdhd`: timescale at 12, duration at 16. */
const timedHeader = (type: 'mvhd' | 'mdhd', timescale: number, duration: number) =>
  box(
    type,
    fields(100, (view) => {
      view.setUint32(12, timescale);
      view.setUint32(16, duration);
    }),
  );

const tkhd = (duration: number) =>
  box(
    'tkhd',
    fields(84, (view) => view.setUint32(20, duration)),
  );
const mehd = (duration: number) =>
  box(
    'mehd',
    fields(8, (view) => view.setUint32(4, duration)),
  );

/** A `sidx` with `references` entries (36-byte payload fits one). */
const sidx = (timescale: number, references: number) =>
  box(
    'sidx',
    fields(36, (view) => {
      view.setUint32(4, 1);
      view.setUint32(8, timescale);
      view.setUint16(22, references);
      view.setUint32(24, 1024);
      view.setUint32(28, 180_000);
    }),
  );

const sampleTable = () =>
  box(
    'stbl',
    box(
      'stts',
      fields(16, (view) => view.setUint32(4, 1)),
    ),
  );

interface Options {
  fragmented?: boolean;
  references?: number | null;
  samples?: boolean;
}

/** `ftyp`, a `moov` claiming 180 s, optionally the fragment index, then media data. */
function file({ fragmented = true, references = 1, samples = false }: Options = {}): Uint8Array {
  const media = box(
    'mdia',
    timedHeader('mdhd', 44_100, 180 * 44_100),
    ...(samples ? [box('minf', sampleTable())] : []),
  );
  const moov = box(
    'moov',
    timedHeader('mvhd', 1000, 180_000),
    box('trak', tkhd(180_000), media),
    ...(fragmented ? [box('mvex', mehd(180_000))] : []),
  );
  const parts = [ftyp(), moov, ...(references === null ? [] : [sidx(1000, references)])];
  parts.push(box('moof', new Uint8Array(16)), box('mdat', new Uint8Array(64).fill(7)));
  const bytes = new Uint8Array(parts.reduce((sum, part) => sum + part.byteLength, 0));
  let offset = 0;
  for (const part of parts) {
    bytes.set(part, offset);
    offset += part.byteLength;
  }
  return bytes;
}

/** Reads a 32-bit field of the first box of `type` found anywhere in the file. */
function field(bytes: Uint8Array, type: string, payloadOffset: number): number {
  const text = new TextDecoder('latin1').decode(bytes);
  const at = text.indexOf(type);
  if (at < 0) throw new Error(`no ${type} box`);
  return new DataView(bytes.buffer, bytes.byteOffset).getUint32(at + 4 + payloadOffset);
}

describe('patchFragmentedMp4', () => {
  it('zeroes every header duration of an indexed fragmented file', () => {
    const bytes = file();
    expect(patchFragmentedMp4(bytes)).toEqual({ patched: true, durationSec: 180 });
    expect(field(bytes, 'mvhd', 16)).toBe(0);
    expect(field(bytes, 'tkhd', 20)).toBe(0);
    expect(field(bytes, 'mdhd', 16)).toBe(0);
    expect(field(bytes, 'mehd', 4)).toBe(0);
    // Timescales are what the index is read against; they must survive.
    expect(field(bytes, 'mvhd', 12)).toBe(1000);
    expect(field(bytes, 'mdhd', 12)).toBe(44_100);
  });

  it('has nothing left to do the second time', () => {
    const bytes = file();
    patchFragmentedMp4(bytes);
    expect(patchFragmentedMp4(bytes).patched).toBe(false);
  });

  it('leaves the audio after the headers untouched', () => {
    const bytes = file();
    const mediaBefore = bytes.slice(-64);
    patchFragmentedMp4(bytes);
    expect(bytes.slice(-64)).toEqual(mediaBefore);
  });

  // Each of these would make iOS cut the track short if the headers were zeroed.
  it('does not touch a file without a fragment index', () => {
    const bytes = file({ references: null });
    const before = bytes.slice();
    expect(patchFragmentedMp4(bytes)).toEqual({ patched: false, durationSec: 180 });
    expect(bytes).toEqual(before);
  });

  it('does not trust an index that lists no fragments', () => {
    const bytes = file({ references: 0 });
    expect(patchFragmentedMp4(bytes).patched).toBe(false);
    expect(field(bytes, 'mvhd', 16)).toBe(180_000);
  });

  it('does not touch a file that is not fragmented', () => {
    const bytes = file({ fragmented: false });
    expect(patchFragmentedMp4(bytes).patched).toBe(false);
    expect(field(bytes, 'mvhd', 16)).toBe(180_000);
  });

  it('does not touch a file whose header describes its own samples', () => {
    const bytes = file({ samples: true });
    expect(patchFragmentedMp4(bytes).patched).toBe(false);
    expect(field(bytes, 'mdhd', 16)).toBe(180 * 44_100);
  });

  it('ignores what is not an MP4', () => {
    const webm = new Uint8Array(64).fill(0x1a);
    expect(patchFragmentedMp4(webm)).toEqual({ patched: false, durationSec: null });
    expect(patchFragmentedMp4(new Uint8Array(8))).toEqual({ patched: false, durationSec: null });
  });

  it('survives a file cut off in the middle of its header', () => {
    const bytes = file().slice(0, 70);
    expect(() => patchFragmentedMp4(bytes)).not.toThrow();
    expect(patchFragmentedMp4(bytes).patched).toBe(false);
  });
});

describe('patchMp4Blob', () => {
  it('returns a patched blob of the same size and type', async () => {
    const original = file();
    const blob = new Blob([original.slice()], { type: 'audio/mp4' });
    const patched = await patchMp4Blob(blob);
    expect(patched).not.toBe(blob);
    expect(patched.size).toBe(blob.size);
    expect(patched.type).toBe('audio/mp4');
    const bytes = new Uint8Array(await patched.arrayBuffer());
    expect(field(bytes, 'mvhd', 16)).toBe(0);
    expect(bytes.slice(-64)).toEqual(original.slice(-64));
  });

  it('hands back the same blob when there is nothing to fix', async () => {
    const plain = new Blob([file({ fragmented: false }).slice()], { type: 'audio/mp4' });
    expect(await patchMp4Blob(plain)).toBe(plain);
    const webm = new Blob([file().slice()], { type: 'audio/webm' });
    expect(await patchMp4Blob(webm)).toBe(webm);
  });
});
