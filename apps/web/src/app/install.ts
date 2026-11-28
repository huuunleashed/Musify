/**
 * "Install app" support. Chromium fires `beforeinstallprompt` when the app is
 * installable; the event has to be kept and replayed from a user gesture.
 * Safari has no such event — there the settings page explains the manual way.
 */

import { create } from 'zustand';

/** Not in the DOM typings yet. */
interface BeforeInstallPromptEvent extends Event {
  prompt: () => Promise<void>;
  userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

interface InstallState {
  /** True while the browser is offering installation. */
  available: boolean;
  /** True once the app runs in its own window. */
  installed: boolean;
  /** Shows the browser's install dialog. Resolves to whether it was accepted. */
  install: () => Promise<boolean>;
}

let pending: BeforeInstallPromptEvent | null = null;

const standalone = () =>
  window.matchMedia('(display-mode: standalone)').matches ||
  ('standalone' in navigator && navigator.standalone === true);

export const useInstall = create<InstallState>((set) => ({
  available: false,
  installed: typeof window !== 'undefined' && standalone(),
  install: async () => {
    const event = pending;
    if (!event) return false;
    pending = null;
    set({ available: false });
    await event.prompt();
    const { outcome } = await event.userChoice;
    return outcome === 'accepted';
  },
}));

/** Call once at startup. */
export function watchInstallability(): void {
  window.addEventListener('beforeinstallprompt', (event) => {
    event.preventDefault(); // keep the browser's own banner away; we offer it in Settings
    pending = event as BeforeInstallPromptEvent;
    useInstall.setState({ available: true });
  });
  window.addEventListener('appinstalled', () => {
    pending = null;
    useInstall.setState({ available: false, installed: true });
  });
}
