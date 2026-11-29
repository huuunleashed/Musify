import { RotateCcw, SlidersVertical } from 'lucide-react';
import { useMemo, useState, type CSSProperties } from 'react';
import { Dialog } from '@/design/Dialog';
import { Range } from '@/design/Range';
import { Switch } from '@/design/Switch';
import { Glass } from '@/glass';
import { appleTouch } from '@/lib/device';
import {
  bandLabel,
  EQ_BANDS,
  EQ_LIMIT_DB,
  EQ_PRESETS,
  logFrequencies,
  presetOf,
  responseAt,
} from './equalizer';
import { useEqualizer } from './equalizerStore';

const signed = (db: number) =>
  `${db > 0 ? '+' : ''}${Number.isInteger(db) ? db : db.toFixed(1)} dB`;

const CURVE_WIDTH = 600;
const CURVE_HEIGHT = 150;
/** The curve's vertical range: a little past the sliders so a preamp shift still shows. */
const CURVE_RANGE_DB = 18;
const CURVE_POINTS = logFrequencies(120);
const LOG_LOW = Math.log10(20);
const LOG_SPAN = Math.log10(20_000) - LOG_LOW;
const xOf = (frequency: number) => ((Math.log10(frequency) - LOG_LOW) / LOG_SPAN) * CURVE_WIDTH;
const yOf = (db: number) =>
  CURVE_HEIGHT / 2 -
  (Math.max(-CURVE_RANGE_DB, Math.min(CURVE_RANGE_DB, db)) / CURVE_RANGE_DB) * (CURVE_HEIGHT / 2);

/** What the chain does to each frequency, drawn as it will be heard. */
function ResponseCurve({
  gains,
  preamp,
  on,
}: {
  gains: readonly number[];
  preamp: number;
  on: boolean;
}) {
  const path = useMemo(() => {
    const points = CURVE_POINTS.map(
      (frequency) =>
        `${xOf(frequency).toFixed(1)},${yOf(on ? responseAt(frequency, gains, preamp) : 0).toFixed(1)}`,
    );
    return `M${points.join(' L')}`;
  }, [gains, preamp, on]);
  return (
    <svg
      viewBox={`0 0 ${CURVE_WIDTH} ${CURVE_HEIGHT}`}
      preserveAspectRatio="none"
      className="h-28 w-full"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="eq-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="var(--accent)" stopOpacity="0.45" />
          <stop offset="100%" stopColor="var(--accent)" stopOpacity="0" />
        </linearGradient>
      </defs>
      {EQ_BANDS.map((band) => (
        <line
          key={band}
          x1={xOf(band)}
          x2={xOf(band)}
          y1={0}
          y2={CURVE_HEIGHT}
          className="stroke-line"
          strokeWidth="1"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      <line
        x1={0}
        x2={CURVE_WIDTH}
        y1={CURVE_HEIGHT / 2}
        y2={CURVE_HEIGHT / 2}
        className="stroke-ink-3"
        strokeDasharray="4 6"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
      />
      <path
        d={`${path} L${CURVE_WIDTH},${CURVE_HEIGHT} L0,${CURVE_HEIGHT} Z`}
        fill="url(#eq-fill)"
      />
      <path
        d={path}
        fill="none"
        stroke="var(--accent)"
        strokeWidth="2.5"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
        className="transition-[d] duration-200"
      />
    </svg>
  );
}

/**
 * One band: a glass knob riding in a sunken glass track. A native range input,
 * invisible on top, does the work, so dragging, the arrow keys and screen
 * readers all behave as they do for any slider.
 */
function Fader({
  index,
  value,
  onChange,
}: {
  index: number;
  value: number;
  onChange: (db: number) => void;
}) {
  const frequency = EQ_BANDS[index] ?? 0;
  const position = (EQ_LIMIT_DB - value) / (EQ_LIMIT_DB * 2);
  const fillTop = Math.min(position, 0.5);
  const fillHeight = Math.abs(position - 0.5);
  return (
    <div className="flex min-w-0 flex-col items-center gap-2">
      <span className="tabular text-[0.6875rem] font-semibold text-ink-2">
        {value > 0 ? '+' : ''}
        {Number.isInteger(value) ? value : value.toFixed(1)}
      </span>
      <div className="relative h-44 w-9">
        <Glass
          variant="sunken"
          optics={{ bezel: 4, refraction: 6 }}
          className="absolute inset-y-2 left-1/2 w-2.5 -translate-x-1/2 rounded-full"
        />
        <span
          aria-hidden="true"
          className="absolute left-1/2 w-1.5 -translate-x-1/2 rounded-full bg-accent transition-[top,height] duration-100"
          style={{
            top: `calc(0.5rem + (100% - 1rem) * ${fillTop})`,
            height: `calc((100% - 1rem) * ${fillHeight})`,
          }}
        />
        <input
          type="range"
          min={-EQ_LIMIT_DB}
          max={EQ_LIMIT_DB}
          step={0.5}
          value={value}
          aria-label={`${bandLabel(frequency)}Hz`}
          aria-valuetext={signed(value)}
          onChange={(event) => onChange(Number(event.target.value))}
          onDoubleClick={() => onChange(0)}
          className="peer absolute inset-0 z-10 m-0 cursor-grab opacity-0 [direction:rtl] [writing-mode:vertical-lr] active:cursor-grabbing"
        />
        <Glass
          variant="clear"
          optics={{ bezel: 9, refraction: 18 }}
          className="pointer-events-none absolute left-1/2 top-[calc(0.5rem+(100%-1rem)*var(--knob-fraction))] size-8 -translate-x-1/2 -translate-y-1/2 rounded-full peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-accent"
          style={{ '--knob-fraction': position } as CSSProperties}
        />
      </div>
      <span className="tabular text-[0.6875rem] text-ink-3">{bandLabel(frequency)}</span>
    </div>
  );
}

/** The equalizer's controls: on/off, presets, the curve, ten bands and a preamp. */
export function EqualizerPanel() {
  const enabled = useEqualizer((state) => state.enabled);
  const gains = useEqualizer((state) => state.gains);
  const preamp = useEqualizer((state) => state.preamp);
  const setEnabled = useEqualizer((state) => state.setEnabled);
  const setGain = useEqualizer((state) => state.setGain);
  const setPreamp = useEqualizer((state) => state.setPreamp);
  const applyPreset = useEqualizer((state) => state.applyPreset);
  const reset = useEqualizer((state) => state.reset);
  const preset = presetOf(gains);
  const onEdit =
    <T,>(change: (value: T) => void) =>
    (value: T) => {
      change(value);
      if (!enabled) setEnabled(true);
    };

  return (
    <div>
      <Switch
        label="Bộ chỉnh âm"
        hint={
          enabled
            ? appleTouch
              ? 'Đang chỉnh âm trên máy này. Trên iPhone và iPad, nhạc sẽ dừng khi khóa màn hình hoặc rời ứng dụng; muốn nghe nền thì tắt chỉnh âm rồi mở lại Musify.'
              : 'Đang chỉnh âm trên thiết bị này.'
            : 'Tắt: nhạc phát nguyên bản.'
        }
        checked={enabled}
        onChange={setEnabled}
      />

      <div role="group" aria-label="Kiểu âm thanh" className="mt-4 flex flex-wrap gap-1.5">
        {EQ_PRESETS.map((item) => (
          <button
            key={item.id}
            type="button"
            aria-pressed={preset?.id === item.id}
            onClick={() => onEdit(applyPreset)(item.id)}
            className="rounded-full bg-wash px-3 py-1.5 text-sm font-medium transition-colors hover:bg-wash-strong aria-pressed:bg-ink aria-pressed:text-on-ink"
          >
            {item.label}
          </button>
        ))}
        {!preset && (
          <span className="rounded-full border border-line px-3 py-1.5 text-sm font-medium text-ink-2">
            Tùy chỉnh
          </span>
        )}
      </div>

      <div className={`mt-5 transition-opacity ${enabled ? '' : 'opacity-55'}`}>
        <ResponseCurve gains={gains} preamp={preamp} on={enabled} />
        <div role="group" aria-label="Các dải tần" className="mt-3 grid grid-cols-10 gap-0.5">
          {EQ_BANDS.map((band, index) => (
            <Fader
              key={band}
              index={index}
              value={gains[index] ?? 0}
              onChange={(db) => onEdit((value: number) => setGain(index, value))(db)}
            />
          ))}
        </div>
        <div className="mt-5 grid items-end gap-4 sm:grid-cols-[minmax(0,1fr)_auto]">
          <Range
            label="Tiền khuếch đại"
            ends={['−12 dB', '+12 dB']}
            min={-EQ_LIMIT_DB}
            max={EQ_LIMIT_DB}
            step={0.5}
            value={preamp}
            format={signed}
            onChange={onEdit(setPreamp)}
          />
          <button
            type="button"
            onClick={reset}
            className="inline-flex min-h-11 items-center justify-center gap-2 rounded-full bg-wash px-4 text-sm font-semibold transition-colors hover:bg-wash-strong"
          >
            <RotateCcw aria-hidden="true" className="size-4" />
            Đặt lại
          </button>
        </div>
        <p className="mt-3 text-xs text-ink-3">Nhấp đúp vào một dải để đưa về 0 dB.</p>
      </div>
    </div>
  );
}

/** Opens the equalizer: an icon in the player, a labelled button in Settings. */
export function EqualizerButton({ variant = 'icon' }: { variant?: 'icon' | 'button' }) {
  const [open, setOpen] = useState(false);
  const enabled = useEqualizer((state) => state.enabled);
  return (
    <>
      {variant === 'icon' ? (
        <button
          type="button"
          onClick={() => setOpen(true)}
          aria-label={enabled ? 'Bộ chỉnh âm: đang bật' : 'Bộ chỉnh âm'}
          className={`grid size-10 place-items-center rounded-full transition-colors hover:bg-wash-strong ${
            enabled ? 'text-accent' : 'text-ink-3 hover:text-ink'
          }`}
        >
          <SlidersVertical aria-hidden="true" className="size-5" />
        </button>
      ) : (
        <button
          type="button"
          onClick={() => setOpen(true)}
          className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong"
        >
          <SlidersVertical aria-hidden="true" className="size-4" />
          {enabled ? 'Bộ chỉnh âm: đang bật' : 'Mở bộ chỉnh âm'}
        </button>
      )}
      <Dialog open={open} onClose={() => setOpen(false)} title="Bộ chỉnh âm" wide>
        <EqualizerPanel />
      </Dialog>
    </>
  );
}
