/**
 * Whether the listener may start music here, and the request to sign in when
 * not. The account module decides (it knows who is signed in and what the
 * server asks for); the player only asks.
 */

import { create } from 'zustand';

let allowed: () => boolean = () => true;

/** Installs the rule. Called once by the account module. */
export function setListenGate(rule: () => boolean): void {
  allowed = rule;
}

export const useSignInPrompt = create<{ open: boolean; show: () => void; hide: () => void }>(
  (set) => ({
    open: false,
    show: () => set({ open: true }),
    hide: () => set({ open: false }),
  }),
);

/** True when music may start; otherwise asks the listener to sign in. */
export function mayListen(): boolean {
  if (allowed()) return true;
  useSignInPrompt.getState().show();
  return false;
}
