import { describe, expect, it } from 'vitest';
import { isAppleTouch } from './device';

const IPHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1';
const IPAD_AS_MAC =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15';
const CHROME_ON_IPHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/142.0 Mobile/15E148 Safari/604.1';
const WINDOWS =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36';

describe('isAppleTouch', () => {
  it('knows an iPhone by name, whichever browser it runs', () => {
    expect(isAppleTouch(IPHONE, 5)).toBe(true);
    expect(isAppleTouch(CHROME_ON_IPHONE, 5)).toBe(true);
  });

  it('knows an iPad that calls itself a Mac by its touch screen', () => {
    expect(isAppleTouch(IPAD_AS_MAC, 5)).toBe(true);
    expect(isAppleTouch(IPAD_AS_MAC, 0)).toBe(false);
  });

  it('leaves everything else alone', () => {
    expect(isAppleTouch(WINDOWS, 10)).toBe(false);
  });
});
