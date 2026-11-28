interface SwitchProps {
  label: string;
  /** One line on what turning it on does. */
  hint?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

/** An on/off setting. The whole row is the control, so it is easy to hit on a phone. */
export function Switch({ label, hint, checked, onChange }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className="flex min-h-11 w-full items-center justify-between gap-4 rounded-2xl text-left"
    >
      <span className="min-w-0">
        <span className="block font-medium">{label}</span>
        {hint && <span className="block text-sm text-ink-2">{hint}</span>}
      </span>
      <span
        aria-hidden="true"
        className={`relative h-7 w-12 shrink-0 rounded-full transition-colors duration-200 ${
          checked ? 'bg-accent' : 'bg-wash-strong'
        }`}
      >
        <span
          className={`absolute left-1 top-1 size-5 rounded-full transition-transform duration-200 ${
            checked ? 'translate-x-5 bg-on-accent' : 'bg-ink-2'
          }`}
        />
      </span>
    </button>
  );
}
