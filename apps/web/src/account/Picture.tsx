import { useState } from 'react';
import { initials } from './model';

/**
 * A person's picture, or their initials when there is none (or it will not
 * load). Decorative: the name is always shown beside it.
 */
export function Avatar({
  name,
  src,
  className = 'size-9 text-xs',
}: {
  name: string;
  src: string | null;
  className?: string;
}) {
  // The address that failed, so a new picture gets a fresh attempt.
  const [failed, setFailed] = useState<string | null>(null);
  return (
    <span
      aria-hidden="true"
      className={`grid shrink-0 place-items-center overflow-hidden rounded-full bg-wash-strong font-semibold ${className}`}
    >
      {src && failed !== src ? (
        <img
          src={src}
          alt=""
          draggable={false}
          onError={() => setFailed(src)}
          className="size-full object-cover"
        />
      ) : (
        initials(name)
      )}
    </span>
  );
}
