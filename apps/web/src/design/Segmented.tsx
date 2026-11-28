interface SegmentedProps<T extends string> {
  label: string;
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
}

/** A labelled row of mutually exclusive choices. */
export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: SegmentedProps<T>) {
  return (
    <fieldset>
      <legend className="text-xs text-ink-2">{label}</legend>
      <div className="mt-1.5 flex gap-1 rounded-full bg-wash p-1 text-xs font-medium">
        {options.map((option) => (
          <button
            key={option.value}
            type="button"
            onClick={() => onChange(option.value)}
            aria-pressed={value === option.value}
            className={`flex-1 whitespace-nowrap rounded-full px-3 py-1.5 transition-colors ${
              value === option.value ? 'bg-ink text-on-ink' : 'text-ink-2 hover:text-ink'
            }`}
          >
            {option.label}
          </button>
        ))}
      </div>
    </fieldset>
  );
}
