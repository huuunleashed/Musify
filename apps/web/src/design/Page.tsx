import { RotateCw } from 'lucide-react';
import { useEffect, type ReactNode } from 'react';

/**
 * Page frame. It runs the full width of the window, inside the gutter. Top
 * padding clears the nav capsule on desktop; bottom padding clears the player
 * dock (and the nav on phones) so the last row is reachable.
 */
export function Page({
  children,
  title,
}: {
  children: ReactNode;
  /** Shown in the browser tab and history. */
  title?: string;
}) {
  useEffect(() => {
    document.title = title ? `${title} · Musify` : 'Musify';
  }, [title]);

  return (
    // Below the phone's top fade (tokens.css), so nothing is faded before scrolling.
    <main className="px-(--gutter) pb-56 pt-[max(2.5rem,calc(env(safe-area-inset-top)+1.25rem))] md:pt-28">
      {children}
    </main>
  );
}

export function PageTitle({ eyebrow, children }: { eyebrow?: ReactNode; children: ReactNode }) {
  return (
    <header>
      {eyebrow && <p className="text-sm font-medium text-ink-2">{eyebrow}</p>}
      <h1 className="font-display mt-1 text-[clamp(2.5rem,7vw,5rem)] font-extrabold leading-[0.95] text-balance">
        {children}
      </h1>
    </header>
  );
}

/** Says what failed and offers the one thing that might fix it. */
export function ErrorNotice({
  title,
  error,
  onRetry,
}: {
  title: string;
  error: unknown;
  onRetry?: () => void;
}) {
  return (
    <div role="alert" className="mt-10 rounded-3xl bg-wash p-6">
      <p className="font-semibold">{title}</p>
      {error instanceof Error && <p className="mt-1 text-sm text-ink-2">{error.message}</p>}
      {onRetry && (
        <button
          type="button"
          onClick={onRetry}
          className="mt-4 inline-flex items-center gap-2 rounded-full bg-ink px-4 py-2 text-sm font-semibold text-on-ink"
        >
          <RotateCw aria-hidden="true" className="size-4" />
          Thử lại
        </button>
      )}
    </div>
  );
}

/** Placeholder rows shaped like a track list. */
export function RowSkeletons({ count = 8 }: { count?: number }) {
  return (
    <div aria-hidden="true" className="mt-8 space-y-2">
      {Array.from({ length: count }, (_, index) => (
        <div key={index} className="h-16 animate-pulse rounded-2xl bg-wash" />
      ))}
    </div>
  );
}

/** An empty list: one line on what goes here, and how to fill it. */
export function EmptyState({
  title,
  hint,
  action,
}: {
  title: string;
  hint: string;
  action?: ReactNode;
}) {
  return (
    <div className="mt-10">
      <p className="font-display text-2xl font-bold">{title}</p>
      <p className="mt-2 text-ink-2">{hint}</p>
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}
