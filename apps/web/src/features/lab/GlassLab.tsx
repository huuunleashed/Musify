import { useQuery } from '@tanstack/react-query';
import { Play } from 'lucide-react';
import {
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type CSSProperties,
  type RefObject,
} from 'react';
import { Page, PageTitle } from '@/design/Page';
import { Range } from '@/design/Range';
import { Segmented } from '@/design/Segmented';
import { Switch } from '@/design/Switch';
import { toast } from '@/design/toast';
import {
  clarityBlur,
  DEFAULT_OPTICS,
  getGlassTrial,
  Glass,
  setGlassTrial,
  subscribeGlassTrial,
  TUNING_LIMITS,
  updateGlassSettings,
  useGlassMode,
  useGlassSettings,
  type GlassMode,
  type GlassTuning,
} from '@/glass';
import { fetchChart, type Track } from '@/lib/api';
import { useMediaQuery } from '@/lib/useMediaQuery';

type OpticKey = 'bezel' | 'refraction' | 'dispersion' | 'specular' | 'lightAngle';

interface Knob {
  key: OpticKey;
  label: string;
  step: number;
  unit?: string;
}

const KNOBS: Knob[] = [
  { key: 'bezel', label: 'Viền cong', step: 1, unit: 'px' },
  { key: 'refraction', label: 'Độ khúc xạ', step: 1, unit: 'px' },
  { key: 'dispersion', label: 'Tán sắc', step: 0.01 },
  { key: 'specular', label: 'Ánh viền', step: 0.05 },
  { key: 'lightAngle', label: 'Hướng sáng', step: 5, unit: '°' },
];

const SHIPPED: GlassTuning = {
  bezel: DEFAULT_OPTICS.bezel,
  refraction: DEFAULT_OPTICS.refraction,
  dispersion: DEFAULT_OPTICS.dispersion,
  specular: DEFAULT_OPTICS.specular,
  lightAngle: DEFAULT_OPTICS.lightAngle,
  frost: null,
};

const MODE_LABEL: Record<GlassMode, string> = {
  refract: 'Khúc xạ',
  frost: 'Kính mờ (trình duyệt này không khúc xạ được)',
  solid: 'Đặc (độ trong suốt đang tắt)',
};

/** Shown while the chart loads or if it fails: something colourful to bend. */
const SWATCHES = Array.from({ length: 24 }, (_, index) => (index * 47) % 360);

function format(value: number, step: number): string {
  return step < 1 ? String(Math.round(value * 100) / 100) : String(Math.round(value));
}

/** A labelled slider for one optic, in its own units. */
function Slider({
  label,
  value,
  min,
  max,
  step,
  display,
  disabled = false,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  display: string;
  disabled?: boolean;
  onChange: (value: number) => void;
}) {
  const fill = ((value - min) / (max - min)) * 100;
  return (
    <label className="block">
      <span className="flex items-baseline justify-between gap-3 text-xs text-ink-2">
        {label}
        <span className="tabular text-ink">{display}</span>
      </span>
      <input
        type="range"
        className="scrubber mt-1.5"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(Number(event.target.value))}
        style={{ '--fill': `${fill}%` } as CSSProperties}
      />
    </label>
  );
}

/**
 * What the samples float over: big type and artwork, twice, so that the
 * scroller can loop without a visible jump.
 */
function Backdrop({ tracks, copy }: { tracks: Track[]; copy: number }) {
  return (
    <div aria-hidden={copy > 0 || undefined} className="space-y-4 p-4">
      <p className="font-display text-[clamp(3rem,8vw,7rem)] font-extrabold leading-[0.9]">
        Kính lỏng, khúc xạ thật.
      </p>
      <div className="grid grid-cols-3 gap-3 sm:grid-cols-4 xl:grid-cols-6">
        {tracks.length > 0
          ? tracks.map((track) =>
              track.thumbnail ? (
                <img
                  key={track.id}
                  src={track.thumbnail}
                  alt=""
                  loading="lazy"
                  className="aspect-square w-full rounded-art object-cover"
                />
              ) : null,
            )
          : SWATCHES.map((hue) => (
              <div
                key={hue}
                className="aspect-square rounded-art"
                style={{
                  background: `linear-gradient(135deg, oklch(0.7 0.17 ${hue}), oklch(0.45 0.2 ${hue + 60}))`,
                }}
              />
            ))}
      </div>
      <p className="text-2xl font-semibold text-ink-2">
        Viền kính bẻ cong những gì nằm bên dưới theo định luật Snell; mỗi kênh màu lệch một chút để
        tạo tán sắc. Phần giữa phẳng nên chỉ làm mờ và nhuộm màu.
      </p>
    </div>
  );
}

/** Scrolls the backdrop slowly so the bending is seen in motion. */
function useDrift(scroller: RefObject<HTMLDivElement | null>, running: boolean) {
  useEffect(() => {
    const element = scroller.current;
    if (!running || !element) return;
    let frame = 0;
    let last = performance.now();
    const step = (now: number) => {
      // About 40 px a second, whatever the frame rate.
      element.scrollTop += ((now - last) / 1000) * 40;
      last = now;
      const half = element.scrollHeight / 2;
      if (half > 0 && element.scrollTop >= half) element.scrollTop -= half;
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [scroller, running]);
}

/**
 * The bench for the glass material. While it is open (and for the rest of the
 * tab's session) every glass surface follows the optics set here, the app's own
 * navigation and player included; the transparency, clarity and lens settings
 * are the listener's real settings.
 */
export default function GlassLab() {
  const settings = useGlassSettings();
  const mode = useGlassMode();
  const trial = useSyncExternalStore(subscribeGlassTrial, getGlassTrial);
  const tuning = trial ?? SHIPPED;
  const reducedMotion = useMediaQuery('(prefers-reduced-motion: reduce)');
  const [drift, setDrift] = useState(!reducedMotion);
  const scroller = useRef<HTMLDivElement>(null);
  useDrift(scroller, drift);

  const chart = useQuery({
    queryKey: ['chart', 'vn'],
    queryFn: ({ signal }) => fetchChart('vn', 100, signal),
  });
  const tracks = chart.data?.results.slice(0, 36) ?? [];

  const autoFrost = clarityBlur(settings.clarity, mode);
  const frost = tuning.frost ?? autoFrost;
  const change = (patch: Partial<GlassTuning>) => setGlassTrial({ ...tuning, ...patch });

  const copy = () => {
    const values = {
      ...Object.fromEntries(KNOBS.map((knob) => [knob.key, tuning[knob.key]])),
      frost: tuning.frost ?? `tự động (${autoFrost}px)`,
      transparency: settings.transparency,
      refraction: settings.refraction,
      clarity: settings.clarity,
    };
    navigator.clipboard.writeText(JSON.stringify(values, null, 2)).then(
      () => toast('Đã sao chép thông số kính.'),
      () => toast('Trình duyệt không cho sao chép.'),
    );
  };

  return (
    <Page title="Glass Lab">
      <PageTitle eyebrow="Phòng thử kính">Glass Lab</PageTitle>
      <p className="mt-4 text-lg text-ink-2">
        Các thanh quang học áp dụng ngay cho mọi bề mặt kính trong ứng dụng, kể cả thanh điều hướng
        và trình phát, cho đến khi đóng thẻ này. Độ trong suốt, độ trong và thấu kính là cài đặt
        thật của bạn và được lưu lại.
      </p>

      <div className="mt-8 grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(20rem,24rem)] lg:items-start">
        <section
          aria-label="Mẫu kính"
          className="relative h-[min(70dvh,46rem)] min-h-[32rem] overflow-hidden rounded-panel bg-wash"
        >
          <div
            ref={scroller}
            className="absolute inset-0 overflow-y-auto overscroll-contain [scrollbar-width:none]"
          >
            <Backdrop tracks={tracks} copy={0} />
            <Backdrop tracks={tracks} copy={1} />
          </div>

          {/* The samples let scrolling through to the backdrop beneath them. */}
          <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-6 p-6">
            <div className="flex items-center gap-4">
              <Glass
                variant="clear"
                className="grid size-20 place-items-center rounded-full"
                aria-label="Mẫu: kính trong"
              >
                <Play aria-hidden="true" className="size-7" />
              </Glass>
              <Glass
                variant="tinted"
                className="rounded-full px-7 py-3 text-sm font-semibold text-on-accent"
              >
                Phát ngay
              </Glass>
            </div>
            <Glass className="w-full max-w-sm rounded-[2rem] p-6">
              <p className="font-display text-2xl font-bold">Thường</p>
              <p className="mt-2 text-sm text-ink-2">Bảng điều khiển, thanh bên, trình phát.</p>
            </Glass>
            <Glass variant="panel" className="w-full max-w-sm rounded-panel p-5">
              <p className="font-semibold">Bảng</p>
              <p className="mt-1 text-sm text-ink-2">
                Menu và tấm điều khiển: nhiều màu nền hơn để chữ luôn dễ đọc.
              </p>
            </Glass>
            <Glass
              aria-label="Mẫu: thanh điều hướng"
              className="flex h-14 w-full max-w-md items-center justify-around rounded-full px-6 text-sm font-medium"
            >
              <span>Khám phá</span>
              <span className="text-ink-2">Tìm kiếm</span>
              <span className="text-ink-2">Thư viện</span>
            </Glass>
          </div>
        </section>

        <Glass
          as="aside"
          variant="panel"
          aria-label="Điều chỉnh kính"
          className="rounded-panel p-5 lg:sticky lg:top-28"
        >
          <p className="text-sm text-ink-2">
            Đang dùng: <span className="font-medium text-ink">{MODE_LABEL[mode]}</span>
          </p>

          <div className="mt-4 space-y-4">
            <Segmented
              label="Độ trong suốt"
              value={settings.transparency}
              options={[
                { value: 'system', label: 'Hệ thống' },
                { value: 'on', label: 'Bật' },
                { value: 'off', label: 'Tắt' },
              ]}
              onChange={(transparency) => updateGlassSettings({ transparency })}
            />
            <Range
              label="Độ trong của kính"
              ends={['Đục', 'Trong']}
              value={settings.clarity}
              disabled={mode === 'solid'}
              onChange={(clarity) => updateGlassSettings({ clarity })}
            />
            <Segmented
              label="Thấu kính"
              value={settings.refraction ? 'on' : 'off'}
              options={[
                { value: 'on', label: 'Khúc xạ' },
                { value: 'off', label: 'Kính mờ' },
              ]}
              onChange={(value) => updateGlassSettings({ refraction: value === 'on' })}
            />
          </div>

          <div className="mt-6 border-t border-wash-strong pt-4">
            <p className="text-xs font-medium uppercase tracking-wide text-ink-3">
              Quang học{trial ? ' · đang thử' : ''}
            </p>
            <div className="mt-3 space-y-3">
              {KNOBS.map((knob) => (
                <Slider
                  key={knob.key}
                  label={knob.label}
                  value={tuning[knob.key]}
                  min={TUNING_LIMITS[knob.key].min}
                  max={TUNING_LIMITS[knob.key].max}
                  step={knob.step}
                  display={`${format(tuning[knob.key], knob.step)}${knob.unit ?? ''}`}
                  disabled={
                    mode === 'solid' && knob.key !== 'specular' && knob.key !== 'lightAngle'
                  }
                  onChange={(value) => change({ [knob.key]: value })}
                />
              ))}
              <Slider
                label="Độ mờ"
                value={frost}
                min={TUNING_LIMITS.frost.min}
                max={TUNING_LIMITS.frost.max}
                step={0.5}
                display={tuning.frost === null ? `tự động · ${autoFrost}px` : `${frost}px`}
                disabled={mode === 'solid'}
                onChange={(value) => change({ frost: value })}
              />
              {tuning.frost !== null && (
                <button
                  type="button"
                  onClick={() => change({ frost: null })}
                  className="text-xs font-medium text-ink-2 underline underline-offset-2 hover:text-ink"
                >
                  Để độ mờ theo độ trong của kính
                </button>
              )}
            </div>
          </div>

          <div className="mt-5">
            <Switch label="Tự cuộn nền" checked={drift} onChange={setDrift} />
          </div>

          <div className="mt-4 flex flex-wrap gap-2">
            <button
              type="button"
              onClick={copy}
              className="rounded-full bg-wash px-4 py-2 text-sm font-semibold transition-colors hover:bg-wash-strong"
            >
              Sao chép thông số
            </button>
            <button
              type="button"
              disabled={!trial}
              onClick={() => setGlassTrial(null)}
              className="rounded-full bg-wash px-4 py-2 text-sm font-semibold transition-colors hover:bg-wash-strong disabled:opacity-50"
            >
              Về mặc định
            </button>
          </div>
        </Glass>
      </div>
    </Page>
  );
}
