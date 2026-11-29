/**
 * The time in Vietnamese words, as people say it: "chín giờ rưỡi",
 * "mười giờ kém mười lăm", with the part of the day. Pure.
 */

const DIGITS = ['không', 'một', 'hai', 'ba', 'bốn', 'năm', 'sáu', 'bảy', 'tám', 'chín'];

/** 1 to 59 in words: "mười lăm", "hai mươi mốt", "ba mươi tư". */
export function numberWords(value: number): string {
  if (value < 10) return DIGITS[value] ?? '';
  const tens = Math.floor(value / 10);
  const ones = value % 10;
  const head = tens === 1 ? 'mười' : `${DIGITS[tens]} mươi`;
  if (ones === 0) return head;
  // After "mươi", one is "mốt" and four is often "tư"; after any ten, five is "lăm".
  const tail =
    ones === 5
      ? 'lăm'
      : ones === 1 && tens > 1
        ? 'mốt'
        : ones === 4 && tens > 1
          ? 'tư'
          : DIGITS[ones];
  return `${head} ${tail}`;
}

/** The part of the day an hour (0–23) falls in. */
export function dayPart(hour: number): string {
  if (hour < 4) return 'đêm';
  if (hour < 11) return 'sáng';
  if (hour < 13) return 'trưa';
  if (hour < 18) return 'chiều';
  if (hour < 22) return 'tối';
  return 'đêm';
}

export interface SpokenTime {
  /** "chín giờ rưỡi" */
  words: string;
  /** "sáng", "chiều"… for the hour named */
  part: string;
}

/**
 * The time as said aloud, on a twelve-hour clock. From :45 on it counts down
 * to the next hour ("kém"), the way people round it.
 */
export function spokenTime(hour: number, minute: number): SpokenTime {
  const counting = minute >= 45;
  const named = counting ? (hour + 1) % 24 : hour;
  const twelve = named % 12 === 0 ? 12 : named % 12;
  const hours = `${numberWords(twelve)} giờ`;
  let words: string;
  if (counting) words = `${hours} kém ${numberWords(60 - minute)}`;
  else if (minute === 0) words = `${hours} đúng`;
  else if (minute === 30) words = `${hours} rưỡi`;
  else words = `${hours} ${numberWords(minute)} phút`;
  return { words, part: dayPart(named) };
}
