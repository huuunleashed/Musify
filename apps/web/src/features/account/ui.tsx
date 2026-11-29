import { useId, type ComponentProps, type ReactNode } from 'react';

export const FIELD =
  'mt-1.5 w-full rounded-2xl bg-wash px-4 py-3 placeholder:text-ink-3 focus:bg-wash-strong';
export const ACTION =
  'inline-flex items-center gap-2 rounded-full bg-wash px-5 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong disabled:opacity-50';
export const DANGER_ACTION =
  'inline-flex items-center gap-2 rounded-full bg-danger/15 px-5 py-2.5 text-sm font-semibold text-danger transition-colors hover:bg-danger/25 disabled:opacity-50';
export const PRIMARY =
  'inline-flex w-full items-center justify-center rounded-full px-6 py-3 font-semibold text-on-accent transition-transform duration-150 active:scale-95 disabled:opacity-60';
export const LINK =
  'text-sm font-medium text-ink-2 underline-offset-4 hover:text-ink hover:underline';

export function Field({
  label,
  hint,
  ...input
}: { label: string; hint?: string } & ComponentProps<'input'>) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="text-sm font-medium text-ink-2">
        {label}
      </label>
      <input
        id={id}
        aria-describedby={hint ? `${id}-hint` : undefined}
        className={FIELD}
        {...input}
      />
      {hint && (
        <p id={`${id}-hint`} className="mt-1 text-xs text-ink-3">
          {hint}
        </p>
      )}
    </div>
  );
}

export function Problem({ children }: { children: ReactNode }) {
  if (!children) return null;
  return (
    <p role="alert" className="text-sm text-warn">
      {children}
    </p>
  );
}

/** A titled block of the account page. */
export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-12">
      <h2 className="font-display text-xl font-bold">{title}</h2>
      <div className="mt-4">{children}</div>
    </section>
  );
}

const WHEN = new Intl.DateTimeFormat('vi-VN', {
  day: 'numeric',
  month: 'numeric',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
});

export function formatWhen(at: number | null): string {
  return at === null ? '—' : WHEN.format(at);
}

export const message = (failure: unknown, fallback: string) =>
  failure instanceof Error && failure.message ? failure.message : fallback;
