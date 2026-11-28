import { useId, type CSSProperties } from 'react';

interface RangeProps {
  label: string;
  /** What the two ends mean, shown under the track. */
  ends: readonly [string, string];
  value: number;
  onChange: (value: number) => void;
  disabled?: boolean;
  /** Defaults to a 0–1 fraction in 5 % steps, shown as a percentage. */
  min?: number;
  max?: number;
  step?: number;
  format?: (value: number) => string;
}

const percent = (value: number) => `${Math.round(value * 100)}%`;

/** A labelled slider for a setting that is a matter of degree. */
export function Range({
  label,
  ends,
  value,
  onChange,
  disabled = false,
  min = 0,
  max = 1,
  step = 0.05,
  format = percent,
}: RangeProps) {
  const id = useId();
  const fill = max > min ? ((value - min) / (max - min)) * 100 : 0;
  return (
    <div>
      <div className="flex items-baseline justify-between text-xs text-ink-2">
        <label htmlFor={id}>{label}</label>
        <span className="tabular">{format(value)}</span>
      </div>
      <input
        id={id}
        type="range"
        className="scrubber mt-1.5"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        aria-valuetext={format(value)}
        onChange={(event) => onChange(Number(event.target.value))}
        style={{ '--fill': `${fill}%` } as CSSProperties}
      />
      <div aria-hidden="true" className="flex justify-between text-[0.6875rem] text-ink-3">
        <span>{ends[0]}</span>
        <span>{ends[1]}</span>
      </div>
    </div>
  );
}
