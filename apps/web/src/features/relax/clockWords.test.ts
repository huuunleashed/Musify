import { describe, expect, it } from 'vitest';
import { dayPart, numberWords, spokenTime } from './clockWords';

describe('the time in words', () => {
  it('says numbers the Vietnamese way', () => {
    expect(numberWords(5)).toBe('năm');
    expect(numberWords(10)).toBe('mười');
    expect(numberWords(11)).toBe('mười một');
    expect(numberWords(15)).toBe('mười lăm');
    expect(numberWords(20)).toBe('hai mươi');
    expect(numberWords(21)).toBe('hai mươi mốt');
    expect(numberWords(24)).toBe('hai mươi tư');
    expect(numberWords(25)).toBe('hai mươi lăm');
    expect(numberWords(14)).toBe('mười bốn');
    expect(numberWords(59)).toBe('năm mươi chín');
  });

  it('rounds to the hour, the half and the quarter to', () => {
    expect(spokenTime(9, 0)).toEqual({ words: 'chín giờ đúng', part: 'sáng' });
    expect(spokenTime(9, 30)).toEqual({ words: 'chín giờ rưỡi', part: 'sáng' });
    expect(spokenTime(14, 25).words).toBe('hai giờ hai mươi lăm phút');
    expect(spokenTime(10, 45)).toEqual({ words: 'mười một giờ kém mười lăm', part: 'trưa' });
    expect(spokenTime(23, 50)).toEqual({ words: 'mười hai giờ kém mười', part: 'đêm' });
    expect(spokenTime(0, 5).words).toBe('mười hai giờ năm phút');
  });

  it('names the part of the day', () => {
    expect(dayPart(2)).toBe('đêm');
    expect(dayPart(7)).toBe('sáng');
    expect(dayPart(12)).toBe('trưa');
    expect(dayPart(16)).toBe('chiều');
    expect(dayPart(20)).toBe('tối');
    expect(dayPart(23)).toBe('đêm');
  });
});
