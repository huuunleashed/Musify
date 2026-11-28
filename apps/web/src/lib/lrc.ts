/** Timed lyrics in LRC form: `[mm:ss.xx] text`, one or more stamps per line. */

export interface LyricLine {
  /** Seconds from the start of the track. */
  time: number;
  text: string;
}

const STAMP = /\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g;

export function parseLrc(source: string): LyricLine[] {
  const lines: LyricLine[] = [];
  for (const raw of source.split(/\r?\n/)) {
    const stamps = [...raw.matchAll(STAMP)];
    if (stamps.length === 0) continue; // metadata tags such as [ar:…] and blank lines
    const text = raw.replace(STAMP, '').trim();
    for (const [, minutes = '0', seconds = '0', fraction = ''] of stamps) {
      // "5" means half a second, "50" too, "500" too: read it as a decimal fraction.
      const time =
        Number(minutes) * 60 + Number(seconds) + (fraction ? Number(`0.${fraction}`) : 0);
      lines.push({ time, text });
    }
  }
  return lines.sort((a, b) => a.time - b.time);
}

/** Index of the line being sung at `position`, or -1 before the first line. */
export function activeLineIndex(lines: readonly LyricLine[], position: number): number {
  let low = 0;
  let high = lines.length - 1;
  let found = -1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    const line = lines[middle];
    if (line && line.time <= position) {
      found = middle;
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  return found;
}
