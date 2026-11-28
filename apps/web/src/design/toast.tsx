import { create } from 'zustand';

interface Toast {
  id: number;
  message: string;
}

interface ToastState {
  toasts: Toast[];
  push: (message: string) => void;
  dismiss: (id: number) => void;
}

const VISIBLE_MS = 2600;
let sequence = 0;

const useToasts = create<ToastState>((set, get) => ({
  toasts: [],
  push: (message) => {
    sequence += 1;
    const id = sequence;
    // One line of feedback at a time: a newer message replaces the older one.
    set({ toasts: [{ id, message }] });
    window.setTimeout(() => get().dismiss(id), VISIBLE_MS);
  },
  dismiss: (id) => set({ toasts: get().toasts.filter((toast) => toast.id !== id) }),
}));

/** Shows a short confirmation, e.g. after adding a track to the queue. */
export function toast(message: string): void {
  useToasts.getState().push(message);
}

/** Mount once. Announces messages to screen readers without stealing focus. */
export function Toasts() {
  const toasts = useToasts((state) => state.toasts);
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed inset-x-0 top-[max(1rem,env(safe-area-inset-top))] z-[70] flex justify-center px-4 md:top-20"
    >
      {toasts.map((item) => (
        <p
          key={item.id}
          className="toast rounded-full bg-ink px-4 py-2 text-sm font-medium text-on-ink shadow-[0_10px_30px_-10px_rgb(0_0_0/0.7)]"
        >
          {item.message}
        </p>
      ))}
    </div>
  );
}
