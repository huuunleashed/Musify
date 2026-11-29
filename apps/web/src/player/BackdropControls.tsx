import { Sparkles } from 'lucide-react';
import {
  SPEED_RANGE,
  STRENGTH_RANGE,
  useMotion,
  useReducedMotion,
  type PlayerBackdrop,
} from '@/design/motion';
import { Popover, usePopover } from '@/design/Popover';
import { Range } from '@/design/Range';

const STYLES: { value: PlayerBackdrop; label: string; hint: string }[] = [
  { value: 'aurora', label: 'Hào quang', hint: 'Các mảng màu trôi và thở chậm.' },
  { value: 'flow', label: 'Lưu chuyển', hint: 'Một vòng màu xoay chậm phía sau.' },
  {
    value: 'pulse',
    label: 'Theo nhịp',
    hint: 'Màu phồng lên theo tiếng trầm và giọng. Trên iPhone và iPad là nhịp mô phỏng, để nhạc vẫn phát khi khóa màn hình.',
  },
  { value: 'still', label: 'Tĩnh', hint: 'Màu của ảnh bìa, không chuyển động.' },
];

const speedLabel = (value: number) => `${value.toFixed(1).replace('.', ',')}×`;

/** Style, tempo and strength of the player's backdrop. */
export function PlayerBackdropControls() {
  const player = useMotion((state) => state.player);
  const speed = useMotion((state) => state.speed);
  const strength = useMotion((state) => state.strength);
  const update = useMotion((state) => state.update);
  const reduced = useReducedMotion();
  const chosen = STYLES.find((style) => style.value === player);

  return (
    <div className="space-y-4">
      <fieldset>
        <legend className="text-xs text-ink-2">Kiểu nền trình phát</legend>
        <div className="mt-1.5 grid grid-cols-2 gap-1.5">
          {STYLES.map((style) => (
            <button
              key={style.value}
              type="button"
              aria-pressed={player === style.value}
              onClick={() => update({ player: style.value })}
              className="min-h-10 rounded-2xl bg-wash px-3 text-sm font-medium transition-colors hover:bg-wash-strong aria-pressed:bg-ink aria-pressed:text-on-ink"
            >
              {style.label}
            </button>
          ))}
        </div>
        <p className="mt-2 text-xs text-ink-2">
          {reduced
            ? 'Đang giảm chuyển động, nên nền đứng yên. Đổi trong Cài đặt › Chuyển động.'
            : chosen?.hint}
        </p>
      </fieldset>
      <Range
        label="Tốc độ"
        ends={['Chậm', 'Nhanh']}
        min={SPEED_RANGE[0]}
        max={SPEED_RANGE[1]}
        step={0.1}
        value={speed}
        format={speedLabel}
        disabled={player === 'still'}
        onChange={(value) => update({ speed: value })}
      />
      <Range
        label="Độ đậm màu"
        ends={['Nhạt', 'Đậm']}
        min={STRENGTH_RANGE[0]}
        max={STRENGTH_RANGE[1]}
        value={strength}
        onChange={(value) => update({ strength: value })}
      />
    </div>
  );
}

/** The player's way into its backdrop settings. */
export function BackdropButton() {
  const popover = usePopover();
  return (
    <>
      <button
        type="button"
        onClick={popover.toggle}
        aria-haspopup="dialog"
        aria-expanded={popover.open}
        aria-label="Hiệu ứng nền"
        className="grid size-10 place-items-center rounded-full text-ink-3 transition-colors hover:bg-wash-strong hover:text-ink aria-expanded:bg-wash-strong"
      >
        <Sparkles aria-hidden="true" className="size-5" />
      </button>
      <Popover
        placement={popover.placement}
        trigger={popover.trigger}
        onClose={popover.close}
        label="Hiệu ứng nền"
        role="dialog"
        wide
      >
        <div className="p-3">
          <h2 className="font-display text-lg font-bold">Hiệu ứng nền</h2>
          <div className="mt-3">
            <PlayerBackdropControls />
          </div>
        </div>
      </Popover>
    </>
  );
}
