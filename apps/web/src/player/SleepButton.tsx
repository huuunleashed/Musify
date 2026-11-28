import { Moon } from 'lucide-react';
import { MenuItem, Popover, usePopover } from '@/design/Popover';
import { toast } from '@/design/toast';
import { usePlayer, type SleepChoice } from './store';

export const SLEEP_CHOICES: { value: SleepChoice; label: string }[] = [
  { value: 15, label: '15 phút' },
  { value: 30, label: '30 phút' },
  { value: 60, label: '1 giờ' },
  { value: 'track', label: 'Hết bài này' },
];

const TIME_FORMAT = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit' });

/** When playback will stop, in words. */
export function sleepSummary(sleep: number | 'track' | null): string {
  if (sleep === null) return 'Hẹn giờ tắt đang tắt';
  if (sleep === 'track') return 'Sẽ dừng khi hết bài này';
  return `Sẽ dừng lúc ${TIME_FORMAT.format(sleep)}`;
}

/** Sleep timer: pause after a while, or at the end of the current track. */
export function SleepButton({ className = '' }: { className?: string }) {
  const sleep = usePlayer((state) => state.sleep);
  const setSleep = usePlayer((state) => state.setSleep);
  const popover = usePopover();
  const choose = (choice: SleepChoice | null) => {
    setSleep(choice);
    popover.close();
    toast(choice === null ? 'Đã tắt hẹn giờ' : sleepSummary(usePlayer.getState().sleep));
  };

  return (
    <>
      <button
        type="button"
        onClick={popover.toggle}
        aria-haspopup="menu"
        aria-expanded={popover.open}
        aria-label={`Hẹn giờ tắt. ${sleepSummary(sleep)}`}
        className={`grid size-10 place-items-center rounded-full transition-colors hover:bg-wash-strong aria-expanded:bg-wash-strong ${
          sleep === null ? 'text-ink-3 hover:text-ink' : 'text-accent'
        } ${className}`}
      >
        <Moon
          aria-hidden="true"
          className="size-5"
          fill={sleep === null ? 'none' : 'currentColor'}
        />
      </button>
      <Popover
        placement={popover.placement}
        trigger={popover.trigger}
        onClose={popover.close}
        label="Hẹn giờ tắt"
      >
        <p className="px-3 pb-1 pt-2 text-xs text-ink-2">{sleepSummary(sleep)}</p>
        {SLEEP_CHOICES.map((choice) => (
          <MenuItem key={choice.label} onSelect={() => choose(choice.value)}>
            {choice.label}
          </MenuItem>
        ))}
        {sleep !== null && (
          <MenuItem danger onSelect={() => choose(null)}>
            Tắt hẹn giờ
          </MenuItem>
        )}
      </Popover>
    </>
  );
}
