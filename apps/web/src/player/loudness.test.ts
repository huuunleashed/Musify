import { afterEach, expect, it, vi } from 'vitest';
import { fetchLoudness } from '@/lib/api';
import { TrackVolume } from './loudness';

vi.mock('@/lib/api', () => ({ fetchLoudness: vi.fn() }));

afterEach(() => {
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it('ignores a late measurement after a skip and reuses it for offline replay', async () => {
  vi.stubGlobal('window', globalThis);
  vi.stubGlobal('navigator', { onLine: true });
  const save = vi.fn();
  vi.stubGlobal('localStorage', { setItem: save });
  vi.mocked(fetchLoudness).mockResolvedValueOnce({ gainDb: -6.0206 });
  const el = { volume: 1, paused: true } as HTMLAudioElement;
  const control = new TrackVolume(() => 0.6);
  control.select(el, 'first', true, false);
  control.select(el, 'local', true, true);
  await vi.waitFor(() => expect(save).toHaveBeenCalled());
  expect(el.volume).toBeCloseTo(0.36);
  control.select(el, 'first', true, true);
  expect(el.volume).toBeCloseTo(0.18);
  control.select(el, 'first', false, true);
  expect(el.volume).toBeCloseTo(0.36);
  expect(fetchLoudness).toHaveBeenCalledTimes(1);
});
