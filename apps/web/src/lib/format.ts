/** `m:ss`, or `h:mm:ss` past an hour. Empty for unknown or non-positive lengths. */
export function formatDuration(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds <= 0) return '';
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const rest = String(total % 60).padStart(2, '0');
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`;
}

/** Like `formatDuration`, but shows `0:00` at the start of a track. */
export function formatClock(seconds: number): string {
  return formatDuration(seconds) || '0:00';
}

/** Lower-cased with Vietnamese tone and vowel marks removed: "Sơn Tùng" → "son tung". */
export function foldText(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/đ/g, 'd')
    .replace(/Đ/g, 'D')
    .toLowerCase();
}

/** Whether `haystack` contains `needle`, ignoring case and diacritics. An empty needle matches. */
export function matchesText(haystack: string, needle: string): boolean {
  const folded = foldText(needle.trim());
  return !folded || foldText(haystack).includes(folded);
}
