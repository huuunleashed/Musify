import { describe, expect, it } from 'vitest';
import { isBusy } from '@/app/pwa-rules';
import { shouldDismiss } from './sheet';

describe('sheet dismissal', () => {
  it('needs a long pull or a quick flick', () => {
    expect(shouldDismiss(200, 0)).toBe(true);
    expect(shouldDismiss(60, 900)).toBe(true);
    expect(shouldDismiss(60, 100)).toBe(false);
    expect(shouldDismiss(10, 2000)).toBe(false); // a tap that happened to move fast
    expect(shouldDismiss(-300, -900)).toBe(false); // upward
  });
});

describe('update timing', () => {
  it('holds an update while audio is playing or about to', () => {
    expect(isBusy('playing')).toBe(true);
    expect(isBusy('loading')).toBe(true);
    expect(isBusy('paused')).toBe(false);
    expect(isBusy('idle')).toBe(false);
    expect(isBusy('error')).toBe(false);
  });
});
