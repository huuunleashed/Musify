/** Small pieces every admin tab uses. */

import { useId, type ComponentProps, type ReactNode } from 'react';
import { Avatar } from '@/account/Picture';
import { addressOf, nameOf, STATUS_LABEL, type ManagedUser, type UserStatus } from './model';

export const BUTTON =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-full bg-wash px-4 py-2 text-sm font-semibold transition-colors hover:bg-wash-strong disabled:pointer-events-none disabled:opacity-50';
export const PRIMARY =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-full bg-ink px-5 py-2 text-sm font-semibold text-on-ink transition-transform duration-150 active:scale-95 disabled:pointer-events-none disabled:opacity-50';
export const DANGER =
  'inline-flex min-h-10 items-center justify-center gap-2 rounded-full bg-danger px-5 py-2 text-sm font-semibold text-canvas transition-transform duration-150 active:scale-95 disabled:pointer-events-none disabled:opacity-50';
export const ICON_BUTTON =
  'grid size-10 shrink-0 place-items-center rounded-full text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink disabled:pointer-events-none disabled:opacity-40';
const INPUT =
  'mt-1.5 w-full rounded-2xl bg-wash px-4 py-2.5 placeholder:text-ink-3 focus:bg-wash-strong';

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
        className={INPUT}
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

export function TextArea({ label, ...input }: { label: string } & ComponentProps<'textarea'>) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="text-sm font-medium text-ink-2">
        {label}
      </label>
      <textarea id={id} className={`${INPUT} min-h-32 resize-y`} {...input} />
    </div>
  );
}

export function Select({
  label,
  children,
  ...select
}: { label: string; children: ReactNode } & ComponentProps<'select'>) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="text-sm font-medium text-ink-2">
        {label}
      </label>
      <select id={id} className={`${INPUT} appearance-auto`} {...select}>
        {children}
      </select>
    </div>
  );
}

/** A failure under a form or a list, said in the server's words. */
export function Problem({ error }: { error: unknown }) {
  if (!error) return null;
  return (
    <p role="alert" className="text-sm text-danger">
      {error instanceof Error ? error.message : 'Không thực hiện được.'}
    </p>
  );
}

const STATUS_TONE: Record<UserStatus, string> = {
  approved: 'bg-accent/15 text-accent',
  pending: 'bg-warn/15 text-warn',
  rejected: 'bg-danger/15 text-danger',
  suspended: 'bg-wash-strong text-ink-2',
};

export function StatusBadge({ status }: { status: UserStatus }) {
  return (
    <span
      className={`inline-flex shrink-0 items-center rounded-full px-2.5 py-0.5 text-xs font-semibold ${STATUS_TONE[status]}`}
    >
      {STATUS_LABEL[status]}
    </span>
  );
}

export function RoleBadge({ role }: { role: ManagedUser['role'] }) {
  if (role !== 'admin') return null;
  return (
    <span className="inline-flex shrink-0 items-center rounded-full bg-ink px-2.5 py-0.5 text-xs font-semibold text-on-ink">
      Quản trị
    </span>
  );
}

/** Picture, name and address: who a row is about. */
export function Person({ user, size = 'size-10 text-sm' }: { user: ManagedUser; size?: string }) {
  const name = nameOf(user);
  return (
    <div className="flex min-w-0 items-center gap-3">
      <Avatar name={name} src={user.avatarUrl} className={size} />
      <div className="min-w-0">
        <p className="truncate font-semibold">{name}</p>
        <p className="truncate text-sm text-ink-2">{addressOf(user)}</p>
      </div>
    </div>
  );
}

/** One large figure with its label, and a line of context under it. */
export function Figure({
  label,
  value,
  detail,
}: {
  label: string;
  value: ReactNode;
  detail?: ReactNode;
}) {
  return (
    <div className="min-w-0">
      <dt className="text-sm text-ink-2">{label}</dt>
      <dd className="font-display tabular mt-1 text-3xl font-bold leading-none sm:text-4xl">
        {value}
      </dd>
      {detail && <dd className="mt-1.5 text-sm text-ink-3">{detail}</dd>}
    </div>
  );
}

/** A filled bar for a share of something. Decorative: the figure is always written beside it. */
export function Meter({ percent, tone = 'bg-accent' }: { percent: number; tone?: string }) {
  return (
    <span
      aria-hidden="true"
      className="block h-1.5 w-full overflow-hidden rounded-full bg-wash-strong"
    >
      <span
        className={`block h-full rounded-full ${tone} transition-[width] duration-500`}
        style={{ width: `${Math.min(100, Math.max(0, percent))}%` }}
      />
    </span>
  );
}

export function Section({
  title,
  action,
  children,
}: {
  title: ReactNode;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="min-w-0">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="font-display text-2xl font-bold">{title}</h2>
        {action}
      </div>
      <div className="mt-5">{children}</div>
    </section>
  );
}
