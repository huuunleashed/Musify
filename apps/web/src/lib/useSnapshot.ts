import { useState } from 'react';

/**
 * The first value that is not null, kept until `scope` changes. For lists made
 * from the listener's history: playing a track changes the history, and a list
 * remade under the listener while they play from it loses their place.
 */
export function useSnapshot<T>(value: T | null, scope = ''): T | null {
  const [kept, setKept] = useState<{ scope: string; value: T | null }>({ scope, value });
  if (kept.scope !== scope || (kept.value === null && value !== null)) {
    // Adjusting state while rendering, as React documents for values derived
    // from props: the render that follows already has the new value.
    setKept({ scope, value });
    return value;
  }
  return kept.value;
}
