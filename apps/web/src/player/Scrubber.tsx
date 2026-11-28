import type { CSSProperties } from 'react';
import { formatClock } from '@/lib/format';
import { usePlayer } from './store';

/** Seek bar with elapsed and remaining time. A native range input, so it is keyboard-operable. */
export function Scrubber() {
  const position = usePlayer((state) => state.position);
  const duration = usePlayer((state) => state.duration);
  const seek = usePlayer((state) => state.seek);
  // In a shared session only those who lead it may move the track.
  const following = usePlayer((state) => state.sharing === 'following');

  const max = Math.max(duration, 1);
  const value = Math.min(position, max);
  const fill = { '--fill': `${(value / max) * 100}%` } as CSSProperties;

  return (
    <div>
      <input
        type="range"
        className="scrubber"
        aria-label="Vị trí phát"
        aria-valuetext={`${formatClock(value)} trên ${formatClock(duration)}`}
        min={0}
        max={max}
        step={1}
        value={value}
        disabled={duration <= 0 || following}
        onChange={(event) => seek(Number(event.target.value))}
        style={fill}
      />
      <div className="tabular mt-1 flex justify-between text-xs text-ink-3">
        <span>{formatClock(value)}</span>
        <span>{duration > 0 ? `-${formatClock(duration - value)}` : ''}</span>
      </div>
    </div>
  );
}
