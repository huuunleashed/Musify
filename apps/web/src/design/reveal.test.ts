import { describe, expect, it } from 'vitest';
import { coveringRadius } from './reveal';

describe('coveringRadius', () => {
  it('reaches the farthest corner of the window', () => {
    expect(coveringRadius({ x: 0, y: 0 }, 300, 400)).toBe(500);
    expect(coveringRadius({ x: 300, y: 400 }, 300, 400)).toBe(500);
    expect(coveringRadius({ x: 150, y: 200 }, 300, 400)).toBe(250);
  });
});
