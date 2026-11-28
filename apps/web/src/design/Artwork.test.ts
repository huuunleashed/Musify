import { describe, expect, it } from 'vitest';
import { artworkSource } from './Artwork';

describe('artworkSource', () => {
  it('uses the bar-free 16:9 thumbnail for small YouTube art', () => {
    expect(artworkSource('https://i.ytimg.com/vi/hGu7BVQy5G0/sddefault.jpg', 'sm')).toEqual({
      src: 'https://i.ytimg.com/vi/hGu7BVQy5G0/mqdefault.jpg',
      zoom: false,
    });
  });

  it('keeps the sharper 4:3 file for large art and zooms past its bars', () => {
    expect(artworkSource('https://i.ytimg.com/vi_webp/abc/hqdefault.webp', 'lg')).toEqual({
      src: 'https://i.ytimg.com/vi_webp/abc/sddefault.webp',
      zoom: true,
    });
  });

  it('asks Google image hosts for the size being drawn', () => {
    const url = 'https://yt3.googleusercontent.com/AbC_d=w60-h60-l90-rj';
    expect(artworkSource(url, 'sm').src).toBe(
      'https://yt3.googleusercontent.com/AbC_d=w160-h160-l90-rj',
    );
    expect(artworkSource(url, 'lg').src).toBe(
      'https://yt3.googleusercontent.com/AbC_d=w544-h544-l90-rj',
    );
    expect(artworkSource('https://lh3.googleusercontent.com/plain', 'sm').src).toBe(
      'https://lh3.googleusercontent.com/plain=w160-h160-l90-rj',
    );
  });

  it('leaves other hosts alone', () => {
    expect(artworkSource('https://example.test/cover.png', 'lg')).toEqual({
      src: 'https://example.test/cover.png',
      zoom: false,
    });
  });
});
