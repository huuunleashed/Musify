/**
 * Profile pictures. The browser crops the chosen image to a square, scales it
 * down and encodes it; the server only stores what it is given (at most 350 KB,
 * as WebP, JPEG or PNG). See "Profile pictures" in docs/api-contract.md.
 */

import { serverUrl } from '@/lib/server';

/** Side of the stored picture, in px. Large enough for the profile page at 2×. */
export const AVATAR_SIZE = 256;
const MAX_SOURCE_BYTES = 15 * 1024 * 1024;
/** The server's rule for ids it will store a picture under. */
const STORABLE_ID = /^[a-zA-Z0-9_-]{4,80}$/;

/**
 * Whether this account can have a picture at all. The admin account's id
 * contains a colon, which the avatar endpoints refuse.
 */
export function canHaveAvatar(userId: string): boolean {
  return STORABLE_ID.test(userId);
}

/** Where an account's picture is served. `version` busts the five-minute cache after a change. */
export function avatarPath(userId: string, version = 0): string {
  const path = serverUrl(`/api/avatars/${encodeURIComponent(userId)}`);
  return version > 0 ? `${path}?v=${version}` : path;
}

/** The largest centred square of an image: what is kept when it is cropped. */
export function centredSquare(
  width: number,
  height: number,
): { x: number; y: number; side: number } {
  const side = Math.min(width, height);
  return { x: (width - side) / 2, y: (height - side) / 2, side };
}

/** Why a chosen file cannot be used, or null if it can be tried. */
export function sourceProblem(file: { type: string; name: string; size: number }): string | null {
  const looksLikeImage =
    file.type.startsWith('image/') || /\.(jpe?g|jfif|png|webp|gif|avif|bmp)$/i.test(file.name);
  if (!looksLikeImage) return 'Hãy chọn một tệp ảnh (JPG, PNG, WebP…).';
  if (file.size > MAX_SOURCE_BYTES) return 'Ảnh quá lớn (tối đa 15 MB).';
  return null;
}

/** Crops, scales and encodes a chosen image. Resolves to a data URL the server accepts. */
export async function compressAvatar(file: File): Promise<string> {
  const problem = sourceProblem(file);
  if (problem) throw new Error(problem);

  let image: ImageBitmap;
  try {
    // Honours the orientation a phone camera records instead of rotating the pixels.
    image = await createImageBitmap(file, { imageOrientation: 'from-image' });
  } catch {
    throw new Error('Trình duyệt không đọc được ảnh này.');
  }
  try {
    const canvas = document.createElement('canvas');
    canvas.width = AVATAR_SIZE;
    canvas.height = AVATAR_SIZE;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('Không xử lý được ảnh này.');
    const { x, y, side } = centredSquare(image.width, image.height);
    context.imageSmoothingQuality = 'high';
    context.drawImage(image, x, y, side, side, 0, 0, AVATAR_SIZE, AVATAR_SIZE);
    const webp = canvas.toDataURL('image/webp', 0.82);
    // A browser that cannot encode WebP answers with a PNG; JPEG is far smaller.
    return webp.startsWith('data:image/webp') ? webp : canvas.toDataURL('image/jpeg', 0.85);
  } finally {
    image.close();
  }
}
