import { useEffect } from 'react';
import { onBeforeSignOut, useAccount } from '@/account/store';
import { startSync } from './engine';

/** Mount once, in the shell: syncs while someone is signed in. */
export function useAccountSync(): void {
  const userId = useAccount((state) =>
    state.status === 'signed-in' ? (state.user?.id ?? null) : null,
  );

  useEffect(() => {
    if (!userId) return;
    const session = startSync(userId);
    // Changes made just before signing out still reach the account.
    const removeHook = onBeforeSignOut(session.flush);
    return () => {
      removeHook();
      session.stop();
    };
  }, [userId]);
}
