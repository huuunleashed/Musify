import { describe, expect, it } from 'vitest';
import { ACCENTS, SCHEMES } from '@/design/theme';
import { WALLPAPER_PRESETS } from '@/design/wallpapers';
import { LOOKS, activeLook } from './looks';

describe('LOOKS', () => {
  it('only uses schemes, accents and pictures that exist', () => {
    const wallpapers = ['none', ...WALLPAPER_PRESETS.map((preset) => preset.id)];
    for (const look of LOOKS) {
      expect(SCHEMES.map((scheme) => scheme.id)).toContain(look.scheme);
      expect(ACCENTS.map((accent) => accent.id)).toContain(look.accent);
      expect(wallpapers).toContain(look.wallpaper);
    }
  });

  it('has no two looks with the same settings', () => {
    const keys = LOOKS.map((look) => `${look.scheme}/${look.accent}/${look.wallpaper}`);
    expect(new Set(keys).size).toBe(keys.length);
  });
});

describe('activeLook', () => {
  it('finds the look the settings amount to', () => {
    expect(
      activeLook(LOOKS, { mode: 'dusk', accent: 'indigo', wallpaper: 'cat-stargazing' })?.id,
    ).toBe('stargazing');
  });

  it('matches nothing when any part differs, or the scheme follows the system', () => {
    expect(
      activeLook(LOOKS, { mode: 'dusk', accent: 'rose', wallpaper: 'cat-stargazing' }),
    ).toBeNull();
    expect(activeLook(LOOKS, { mode: 'system', accent: 'artwork', wallpaper: 'none' })).toBeNull();
  });
});
