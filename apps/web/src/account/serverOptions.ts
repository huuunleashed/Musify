/**
 * What this server offers and asks for, read once at start-up: whether it can
 * send password reset codes, and whether listening needs an account.
 */

import { create } from 'zustand';
import { api } from '@/lib/api';

interface ServerOptions {
  /** False until the server has answered. */
  loaded: boolean;
  passwordReset: boolean;
  /** Audio is only for signed-in listeners (the server's default). */
  listenRequiresAccount: boolean;
}

export const useServerOptions = create<ServerOptions>(() => ({
  loaded: false,
  passwordReset: false,
  // Until the server says otherwise, assume what it does by default.
  listenRequiresAccount: true,
}));

export async function loadServerOptions(): Promise<void> {
  try {
    const answer = await api<{ passwordReset?: unknown; listenRequiresAccount?: unknown }>(
      '/auth/options',
    );
    useServerOptions.setState({
      loaded: true,
      passwordReset: answer.passwordReset === true,
      listenRequiresAccount: answer.listenRequiresAccount !== false,
    });
  } catch {
    // Offline or unreachable: keep the defaults; the server enforces its own rule anyway.
  }
}
