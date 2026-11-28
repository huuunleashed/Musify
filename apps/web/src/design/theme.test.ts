import { describe, expect, it } from 'vitest';
import {
  ACCENTS,
  DEFAULT_THEME,
  SCHEMES,
  accentHue,
  accentPalette,
  parseThemeSettings,
  resolveScheme,
  toneOf,
} from './theme';

describe('resolveScheme', () => {
  it('follows the OS only in system mode', () => {
    expect(resolveScheme('system', true)).toBe('light');
    expect(resolveScheme('system', false)).toBe('dark');
    expect(resolveScheme('dark', true)).toBe('dark');
    expect(resolveScheme('oled', true)).toBe('oled');
    expect(resolveScheme('light', false)).toBe('light');
    expect(resolveScheme('paper', false)).toBe('paper');
    expect(resolveScheme('dusk', true)).toBe('dusk');
  });
});

describe('toneOf', () => {
  it('puts every scheme on one side', () => {
    expect(toneOf('dark')).toBe('dark');
    expect(toneOf('oled')).toBe('dark');
    expect(toneOf('espresso')).toBe('dark');
    expect(toneOf('dusk')).toBe('dark');
    expect(toneOf('light')).toBe('light');
    expect(toneOf('paper')).toBe('light');
  });

  it('gives each scheme a browser chrome colour', () => {
    for (const scheme of SCHEMES) expect(scheme.chrome).toMatch(/^#[0-9a-f]{6}$/);
  });
});

describe('parseThemeSettings', () => {
  it('returns defaults for missing or broken storage', () => {
    expect(parseThemeSettings(null)).toEqual(DEFAULT_THEME);
    expect(parseThemeSettings('{')).toEqual(DEFAULT_THEME);
    expect(parseThemeSettings('"dark"')).toEqual(DEFAULT_THEME);
  });

  it('keeps valid values and replaces unknown ones field by field', () => {
    expect(parseThemeSettings('{"mode":"light","accent":"teal","aurora":"subtle"}')).toEqual({
      mode: 'light',
      accent: 'teal',
      aurora: 'subtle',
    });
    expect(parseThemeSettings('{"mode":"espresso","accent":"rose","aurora":"off"}')).toEqual({
      mode: 'espresso',
      accent: 'rose',
      aurora: 'off',
    });
    expect(parseThemeSettings('{"mode":"neon","accent":"teal","aurora":7}')).toEqual({
      ...DEFAULT_THEME,
      accent: 'teal',
    });
  });
});

describe('accents', () => {
  it('pins a hue for every accent but the artwork one', () => {
    expect(accentHue('artwork')).toBeNull();
    for (const accent of ACCENTS.filter((item) => item.id !== 'artwork')) {
      expect(accentHue(accent.id)).toBe(accent.hue);
    }
  });

  it('lights the aurora in a pinned accent and leaves it to the artwork otherwise', () => {
    expect(accentPalette('artwork')).toBeNull();
    const crimson = accentPalette('crimson');
    expect(crimson?.accentHue).toBe(348);
    expect(crimson?.lights[0]).toBe('hsl(348 72% 54%)');
  });

  it('keeps graphite nearly grey', () => {
    const graphite = accentPalette('graphite');
    expect(graphite).not.toBeNull();
    for (const light of graphite?.lights ?? []) {
      expect(Number(/hsl\(\d+ (\d+)%/.exec(light)?.[1])).toBeLessThan(10);
    }
  });
});
