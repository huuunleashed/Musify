/**
 * Header fix for fragmented MP4 audio (YouTube DASH, `ftyp dash`).
 *
 * These files state the track's duration twice: in the `moov` headers
 * (`mvhd`, `tkhd`, `mdhd`, `mehd`, `elst`) and again through the fragment index
 * (`sidx`). Apple's media stack on iOS adds the two, so a three-minute track
 * shows as six and the seek bar is wrong for the whole play. Zeroing the header
 * durations leaves only the index, which every player reads correctly.
 *
 * Ported from the legacy app, where this was found the hard way. The guards are
 * part of the fix: without a valid `sidx` the header durations are the only ones
 * there are, and zeroing them makes iOS cut the track short.
 */

/** Everything this touches sits in the first boxes of the file. */
export const MP4_SCAN_LIMIT = 64 * 1024;

interface Box {
  type: string;
  headerSize: number;
  payloadStart: number;
  end: number;
}

function fourCC(view: DataView, offset: number): string {
  return String.fromCharCode(
    view.getUint8(offset),
    view.getUint8(offset + 1),
    view.getUint8(offset + 2),
    view.getUint8(offset + 3),
  );
}

function uint64(view: DataView, offset: number): number {
  return view.getUint32(offset) * 0x1_0000_0000 + view.getUint32(offset + 4);
}

function readBox(view: DataView, offset: number, limit: number): Box | null {
  if (offset + 8 > limit) return null;
  let size = view.getUint32(offset);
  let headerSize = 8;
  if (size === 1) {
    // 64-bit size follows the type.
    if (offset + 16 > limit) return null;
    size = uint64(view, offset + 8);
    headerSize = 16;
  } else if (size === 0) {
    // "To the end of the file."
    size = limit - offset;
  }
  if (!Number.isFinite(size) || size < headerSize) return null;
  return {
    type: fourCC(view, offset + 4),
    headerSize,
    payloadStart: offset + headerSize,
    end: offset + size,
  };
}

/** Does this `sidx` actually index fragments? An empty one cannot stand in for the header. */
function indexesFragments(view: DataView, box: Box): boolean {
  const p = box.payloadStart;
  if (p + 24 > box.end) return false;
  const version = view.getUint8(p);
  const timescale = view.getUint32(p + 8);
  const countAt = p + 12 + (version === 1 ? 16 : 8) + 2;
  if (timescale === 0 || countAt + 2 > box.end) return false;
  const references = view.getUint16(countAt);
  return references > 0 && countAt + 2 + references * 12 <= box.end;
}

export interface Mp4Patch {
  /** Whether any byte was changed. */
  patched: boolean;
  /** The duration the header claimed, when it could be read. */
  durationSec: number | null;
}

/**
 * Patches the opening bytes of an MP4 in place. Safe to call on anything: files
 * that are not fragmented MP4, or lack what the fix relies on, are left alone.
 */
export function patchFragmentedMp4(bytes: Uint8Array): Mp4Patch {
  const untouched: Mp4Patch = { patched: false, durationSec: null };
  if (bytes.byteLength < 32) return untouched;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const first = fourCC(view, 4);
  if (first !== 'ftyp' && first !== 'moov' && first !== 'free' && first !== 'wide')
    return untouched;

  // Top level: find `moov` and a usable `sidx` before the media data begins.
  let moov: Box | null = null;
  let indexed = false;
  const limit = Math.min(bytes.byteLength, MP4_SCAN_LIMIT);
  for (let offset = 0; offset + 8 <= limit;) {
    const box = readBox(view, offset, bytes.byteLength);
    if (!box) break;
    const whole = box.end <= bytes.byteLength;
    if (box.type === 'moov' && whole) moov = box;
    else if (box.type === 'sidx' && whole) indexed ||= indexesFragments(view, box);
    else if (box.type === 'moof' || box.type === 'mdat' || !whole) break;
    offset = box.end;
  }
  if (!moov) return untouched;

  // Collected by the walk below; an object, so the checker does not assume the
  // initial values survive the nested function calls.
  const found: { fragmented: boolean; sampleTable: boolean; durationSec: number | null } = {
    fragmented: false,
    sampleTable: false,
    durationSec: null,
  };
  /** Byte ranges to zero: [offset, width]. */
  const zero: [number, 4 | 8][] = [];

  /** A duration field that follows a timescale, in the two layouts the format allows. */
  const timed = (payload: number, end: number, keepDuration: boolean) => {
    const version = view.getUint8(payload);
    if (version === 0 && payload + 20 <= end) {
      const timescale = view.getUint32(payload + 12);
      const duration = view.getUint32(payload + 16);
      if (keepDuration && timescale > 0 && duration > 0) found.durationSec = duration / timescale;
      if (duration !== 0) zero.push([payload + 16, 4]);
    } else if (version === 1 && payload + 32 <= end) {
      const timescale = view.getUint32(payload + 20);
      const duration = uint64(view, payload + 24);
      if (keepDuration && timescale > 0 && duration > 0) found.durationSec = duration / timescale;
      if (duration !== 0) zero.push([payload + 24, 8]);
    }
  };

  const scan = (start: number, end: number, parent: string) => {
    for (let offset = start; offset + 8 <= end;) {
      const box = readBox(view, offset, end);
      if (!box || box.end > end) break;
      const p = box.payloadStart;
      const version = view.getUint8(p);

      if (box.type === 'mvex' && parent === 'moov') {
        found.fragmented = true;
        scan(p, box.end, 'mvex');
      } else if (box.type === 'mehd' && parent === 'mvex') {
        if (version === 0 && p + 8 <= box.end) {
          if (view.getUint32(p + 4) !== 0) zero.push([p + 4, 4]);
        } else if (version === 1 && p + 12 <= box.end) {
          if (uint64(view, p + 4) !== 0) zero.push([p + 4, 8]);
        }
      } else if (box.type === 'mvhd' && parent === 'moov') {
        timed(p, box.end, true);
      } else if (box.type === 'mdhd' && parent === 'mdia') {
        // The movie header's duration wins when both can be read.
        timed(p, box.end, found.durationSec === null);
      } else if (box.type === 'tkhd' && parent === 'trak') {
        if (version === 0 && p + 24 <= box.end) {
          if (view.getUint32(p + 20) !== 0) zero.push([p + 20, 4]);
        } else if (version === 1 && p + 36 <= box.end) {
          if (uint64(view, p + 28) !== 0) zero.push([p + 28, 8]);
        }
      } else if (box.type === 'elst' && parent === 'edts') {
        // Only the simple case: a single edit that starts at or after zero.
        if (p + 8 <= box.end && view.getUint32(p + 4) === 1) {
          if (version === 0 && p + 20 <= box.end) {
            if (view.getUint32(p + 8) > 0 && view.getInt32(p + 12) >= 0) zero.push([p + 8, 4]);
          } else if (version === 1 && p + 28 <= box.end) {
            if (uint64(view, p + 8) > 0 && view.getInt32(p + 16) >= 0) zero.push([p + 8, 8]);
          }
        }
      } else if (box.type === 'stsz' && parent === 'stbl') {
        if (p + 12 <= box.end && view.getUint32(p + 8) > 0) found.sampleTable = true;
      } else if (box.type === 'stts' && parent === 'stbl') {
        if (p + 8 <= box.end && view.getUint32(p + 4) > 0) found.sampleTable = true;
      } else if (['trak', 'edts', 'mdia', 'minf', 'stbl'].includes(box.type)) {
        scan(p, box.end, box.type);
      }
      offset = box.end;
    }
  };
  scan(moov.payloadStart, moov.end, 'moov');

  // Not fragmented, samples described in the header, or nothing to index the
  // fragments: the header durations are needed as they are.
  if (!found.fragmented || found.sampleTable || !indexed || zero.length === 0) {
    return { patched: false, durationSec: found.durationSec };
  }
  for (const [offset, width] of zero) {
    view.setUint32(offset, 0);
    if (width === 8) view.setUint32(offset + 4, 0);
  }
  return { patched: true, durationSec: found.durationSec };
}

/**
 * The same fix for a stored file. Only the first 64 KB are read and rewritten;
 * the rest of the blob is reused as it is, so nothing large is copied.
 */
export async function patchMp4Blob(blob: Blob): Promise<Blob> {
  if (blob.size < 32) return blob;
  const type = blob.type.toLowerCase();
  if (type && !/mp4|m4a|octet-stream/.test(type)) return blob;
  try {
    const headLength = Math.min(blob.size, MP4_SCAN_LIMIT);
    const head = new Uint8Array(await blob.slice(0, headLength).arrayBuffer());
    if (!patchFragmentedMp4(head).patched) return blob;
    return new Blob([head, blob.slice(headLength)], { type: blob.type || 'audio/mp4' });
  } catch {
    // An unreadable blob is no worse off unpatched.
    return blob;
  }
}
