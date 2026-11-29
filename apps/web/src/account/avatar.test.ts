import { describe, expect, it } from 'vitest';
import { centredSquare, pictureUrl, sourceProblem } from './avatar';

describe('pictureUrl', () => {
  it('keeps the versioned address the server gave', () => {
    expect(pictureUrl('/api/avatars/user_42?v=1795800000000')).toBe(
      '/api/avatars/user_42?v=1795800000000',
    );
  });

  it('refuses anything that is not one of the server’s pictures', () => {
    expect(pictureUrl(null)).toBeNull();
    expect(pictureUrl('https://evil.example/a.png')).toBeNull();
    expect(pictureUrl('/api/search?q=x')).toBeNull();
  });
});

describe('centredSquare', () => {
  it('keeps the middle of a wide image', () => {
    expect(centredSquare(400, 200)).toEqual({ x: 100, y: 0, side: 200 });
  });

  it('keeps the middle of a tall image', () => {
    expect(centredSquare(300, 500)).toEqual({ x: 0, y: 100, side: 300 });
  });

  it('keeps a square whole', () => {
    expect(centredSquare(256, 256)).toEqual({ x: 0, y: 0, side: 256 });
  });
});

describe('sourceProblem', () => {
  it('lets images through, by type or by name', () => {
    expect(sourceProblem({ type: 'image/png', name: 'a.png', size: 1000 })).toBeNull();
    expect(sourceProblem({ type: '', name: 'IMG_0042.JFIF', size: 1000 })).toBeNull();
  });

  it('stops what is not an image, and what is too large', () => {
    expect(sourceProblem({ type: 'application/pdf', name: 'cv.pdf', size: 1000 })).toContain(
      'tệp ảnh',
    );
    expect(sourceProblem({ type: 'image/jpeg', name: 'a.jpg', size: 16 * 1024 * 1024 })).toContain(
      '15 MB',
    );
  });
});
