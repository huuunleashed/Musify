/**
 * The Musify Conclude poster: a 1080 × 1920 picture to save or share. Drawn on a
 * canvas; the layout is fixed, so it reads the same wherever it is posted.
 * It is its own dark canvas whatever the app's scheme, which is why it may use
 * literal colours.
 */

import { artworkSource } from '@/design/Artwork';
import { periodLabel } from '@/library/periods';
import { PERSONA_MIN_PLAYS, type ConcludeReport } from './report';

const WIDTH = 1080;
const HEIGHT = 1920;
const MARGIN = 96;
const DISPLAY = '"Bricolage Grotesque Variable", "Be Vietnam Pro", sans-serif';
const SANS = '"Be Vietnam Pro", system-ui, sans-serif';
const INK = '#f4f5f8';
const INK_2 = 'rgba(244, 245, 248, 0.7)';
const INK_3 = 'rgba(244, 245, 248, 0.5)';
const COUNT = new Intl.NumberFormat('vi-VN');

/** Cuts `text` with an ellipsis until it fits `width` in the current font. */
function fit(context: CanvasRenderingContext2D, text: string, width: number): string {
  if (context.measureText(text).width <= width) return text;
  let cut = text;
  while (cut.length > 1 && context.measureText(`${cut}…`).width > width) cut = cut.slice(0, -1);
  return `${cut.trimEnd()}…`;
}

/** The artwork, if its host lets a canvas read it; otherwise the poster goes without. */
function loadArtwork(url: string | null): Promise<HTMLImageElement | null> {
  if (!url) return Promise.resolve(null);
  return new Promise((resolve) => {
    const image = new Image();
    image.crossOrigin = 'anonymous';
    image.referrerPolicy = 'no-referrer';
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = artworkSource(url, 'lg').src;
  });
}

function glow(
  context: CanvasRenderingContext2D,
  x: number,
  y: number,
  radius: number,
  colour: string,
) {
  const gradient = context.createRadialGradient(x, y, 0, x, y, radius);
  gradient.addColorStop(0, `${colour}aa`);
  gradient.addColorStop(1, `${colour}00`);
  context.fillStyle = gradient;
  context.fillRect(0, 0, WIDTH, HEIGHT);
}

/** Square crop of the middle of an image (YouTube's 4:3 frames carry black bars). */
function drawSquare(
  context: CanvasRenderingContext2D,
  image: HTMLImageElement,
  x: number,
  y: number,
  size: number,
) {
  const side = Math.min(image.naturalWidth, image.naturalHeight) * 0.75;
  const sx = (image.naturalWidth - side) / 2;
  const sy = (image.naturalHeight - side) / 2;
  context.save();
  context.beginPath();
  context.roundRect(x, y, size, size, 28);
  context.clip();
  context.drawImage(image, sx, sy, side, side, x, y, size, size);
  context.restore();
}

export async function drawPoster(report: ConcludeReport, owner: string | null): Promise<Blob> {
  const canvas = document.createElement('canvas');
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Trình duyệt không vẽ được ảnh.');

  await Promise.all([
    document.fonts.load(`800 100px ${DISPLAY}`),
    document.fonts.load(`600 40px ${SANS}`),
    document.fonts.load(`400 40px ${SANS}`),
  ]).catch(() => undefined);
  const top = report.topTracks[0] ?? null;
  const artwork = await loadArtwork(top?.track.thumbnail ?? null);
  const [first, second] = report.persona.colors;

  context.fillStyle = '#0b0c12';
  context.fillRect(0, 0, WIDTH, HEIGHT);
  glow(context, 160, 260, 980, first);
  glow(context, 980, 1560, 1100, second);
  context.textBaseline = 'alphabetic';
  if ('fontStretch' in context) context.fontStretch = 'semi-condensed';

  let y = MARGIN + 40;
  context.fillStyle = INK_2;
  context.font = `600 38px ${SANS}`;
  context.fillText(
    fit(context, owner ? `Musify Conclude · ${owner}` : 'Musify Conclude', WIDTH - MARGIN * 2),
    MARGIN,
    y,
  );

  y += 250;
  context.fillStyle = INK;
  const { period } = report;
  if (period.level === 'year') {
    context.font = `800 270px ${DISPLAY}`;
    context.fillText(String(period.year), MARGIN - 8, y);
  } else {
    context.font = `800 200px ${DISPLAY}`;
    context.fillText(`Tháng ${period.month}`, MARGIN - 8, y - 40);
    context.fillStyle = INK_2;
    context.font = `600 64px ${SANS}`;
    context.fillText(String(period.year), MARGIN, y + 30);
    context.fillStyle = INK;
    y += 50;
  }

  y += 90;
  context.font = `800 96px ${DISPLAY}`;
  const minutes = COUNT.format(Math.round(report.seconds / 60));
  context.fillText(minutes, MARGIN, y + 60);
  const minutesWidth = context.measureText(minutes).width;
  context.fillStyle = INK_2;
  context.font = `400 40px ${SANS}`;
  context.fillText('phút nghe nhạc', MARGIN + minutesWidth + 24, y + 60);

  y += 140;
  if (top) {
    const size = 300;
    if (artwork) drawSquare(context, artwork, MARGIN, y, size);
    const left = artwork ? MARGIN + size + 48 : MARGIN;
    const room = WIDTH - MARGIN - left;
    context.fillStyle = INK_3;
    context.font = `600 32px ${SANS}`;
    context.fillText(
      period.level === 'year' ? 'Bài hát của năm' : 'Bài hát của tháng',
      left,
      y + 50,
    );
    context.fillStyle = INK;
    context.font = `800 64px ${DISPLAY}`;
    context.fillText(fit(context, top.track.title, room), left, y + 132);
    context.fillStyle = INK_2;
    context.font = `400 36px ${SANS}`;
    context.fillText(fit(context, top.track.artist, room), left, y + 190);
    context.fillText(`${COUNT.format(top.plays)} lượt nghe`, left, y + 246);
    y += size + 110;
  }

  const rest = report.topTracks.slice(0, 5);
  if (rest.length > 0) {
    context.fillStyle = INK_3;
    context.font = `600 32px ${SANS}`;
    context.fillText('Nghe nhiều nhất', MARGIN, y);
    y += 30;
    rest.forEach((rank, index) => {
      y += 72;
      context.fillStyle = INK_3;
      context.font = `800 48px ${DISPLAY}`;
      context.fillText(String(index + 1), MARGIN, y);
      context.fillStyle = INK;
      context.font = `600 38px ${SANS}`;
      const line = `${rank.track.title} — ${rank.track.artist}`;
      context.fillText(fit(context, line, WIDTH - MARGIN * 2 - 72), MARGIN + 72, y);
    });
    y += 110;
  }

  const artists = report.topArtists.slice(0, 3).map((artist) => artist.name);
  if (artists.length > 0) {
    context.fillStyle = INK_3;
    context.font = `600 32px ${SANS}`;
    context.fillText('Nghệ sĩ gắn bó', MARGIN, y);
    context.fillStyle = INK;
    context.font = `800 60px ${DISPLAY}`;
    context.fillText(fit(context, artists.join(' · '), WIDTH - MARGIN * 2), MARGIN, y + 76);
    y += 180;
  }

  // As on the page: below a handful of plays a persona would be a guess.
  if (report.plays >= PERSONA_MIN_PLAYS) {
    context.fillStyle = INK_3;
    context.font = `600 32px ${SANS}`;
    context.fillText('Bạn là', MARGIN, y);
    context.fillStyle = INK;
    context.font = `800 72px ${DISPLAY}`;
    context.fillText(fit(context, report.persona.name, WIDTH - MARGIN * 2), MARGIN, y + 86);
  }

  context.fillStyle = INK_3;
  context.font = `400 30px ${SANS}`;
  context.fillText(
    `${periodLabel(report.period)} · ${COUNT.format(report.plays)} lượt · ${COUNT.format(report.tracks)} bài · ${COUNT.format(report.activeDays)} ngày`,
    MARGIN,
    HEIGHT - MARGIN,
  );

  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => (blob ? resolve(blob) : reject(new Error('Không tạo được ảnh.'))),
      'image/png',
    );
  });
}

/** Opens the share sheet where there is one (phones), else saves the file. */
export async function sharePoster(blob: Blob, name: string): Promise<'shared' | 'saved'> {
  const file = new File([blob], name, { type: 'image/png' });
  if (typeof navigator.canShare === 'function' && navigator.canShare({ files: [file] })) {
    try {
      await navigator.share({ files: [file], title: 'Musify Conclude' });
      return 'shared';
    } catch (error) {
      // Closing the sheet is not a failure; anything else falls back to saving.
      if (error instanceof DOMException && error.name === 'AbortError') return 'shared';
    }
  }
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 10_000);
  return 'saved';
}
