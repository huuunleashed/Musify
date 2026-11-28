import { describe, expect, it } from 'vitest';
import { DEFAULT_GLASS_SETTINGS, parseGlassSettings, resolveGlassMode } from './mode';

const blink = { prefersReducedTransparency: false, supportsBackdropRefraction: true };

describe('resolveGlassMode', () => {
  it('refracts where the browser can and the user allows it', () => {
    expect(resolveGlassMode(DEFAULT_GLASS_SETTINGS, blink)).toBe('refract');
  });

  it('falls back to frost without backdrop refraction or with the lens switched off', () => {
    expect(
      resolveGlassMode(DEFAULT_GLASS_SETTINGS, { ...blink, supportsBackdropRefraction: false }),
    ).toBe('frost');
    expect(resolveGlassMode({ transparency: 'system', refraction: false }, blink)).toBe('frost');
  });

  it('stays transparent by default, whatever the OS prefers', () => {
    const reduced = { ...blink, prefersReducedTransparency: true };
    expect(resolveGlassMode(DEFAULT_GLASS_SETTINGS, reduced)).toBe('refract');
  });

  it('follows the OS preference only when set to system', () => {
    const reduced = { ...blink, prefersReducedTransparency: true };
    expect(resolveGlassMode({ transparency: 'system', refraction: true }, reduced)).toBe('solid');
    expect(resolveGlassMode({ transparency: 'on', refraction: true }, reduced)).toBe('refract');
    expect(resolveGlassMode({ transparency: 'off', refraction: true }, blink)).toBe('solid');
  });
});

describe('parseGlassSettings', () => {
  it('returns defaults for missing, malformed or wrongly typed input', () => {
    expect(parseGlassSettings(null)).toEqual(DEFAULT_GLASS_SETTINGS);
    expect(parseGlassSettings('{nope')).toEqual(DEFAULT_GLASS_SETTINGS);
    expect(parseGlassSettings('{"transparency":"maybe","refraction":"yes"}')).toEqual(
      DEFAULT_GLASS_SETTINGS,
    );
  });

  it('keeps valid stored values', () => {
    expect(parseGlassSettings('{"transparency":"on","refraction":false,"clarity":0.85}')).toEqual({
      transparency: 'on',
      refraction: false,
      clarity: 0.85,
    });
  });

  it('gives settings saved before clarity existed the default clarity', () => {
    expect(parseGlassSettings('{"transparency":"on","refraction":true}').clarity).toBe(
      DEFAULT_GLASS_SETTINGS.clarity,
    );
  });

  it('keeps clarity inside its range', () => {
    expect(parseGlassSettings('{"clarity":7}').clarity).toBe(1);
    expect(parseGlassSettings('{"clarity":-1}').clarity).toBe(0);
    expect(parseGlassSettings('{"clarity":"clear"}').clarity).toBe(DEFAULT_GLASS_SETTINGS.clarity);
  });
});
