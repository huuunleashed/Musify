import { LEVEL_LABEL, type NoticeLevel } from './notices';

const LEVEL_TONE: Record<NoticeLevel, string> = {
  info: 'bg-wash-strong text-ink-2',
  update: 'bg-accent/15 text-accent',
  warning: 'bg-warn/15 text-warn',
  urgent: 'bg-danger/15 text-danger',
};

/** How much an announcement matters, in a word. */
export function LevelBadge({ level }: { level: NoticeLevel }) {
  return (
    <span
      className={`inline-flex shrink-0 items-center rounded-full px-2.5 py-0.5 text-xs font-semibold ${LEVEL_TONE[level]}`}
    >
      {LEVEL_LABEL[level]}
    </span>
  );
}
