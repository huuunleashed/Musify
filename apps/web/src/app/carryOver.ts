// Imported first by main.tsx: the stores read localStorage as soon as they load, so
// data kept under the app's former name has to be in place before any of them does.
import { moveStoredKeys } from '@/lib/formerNames';

for (const storage of ['localStorage', 'sessionStorage'] as const) {
  try {
    moveStoredKeys(window[storage]);
  } catch {
    // Storage is blocked in this browser: there is nothing to carry over either.
  }
}
