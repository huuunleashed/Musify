import { X } from 'lucide-react';
import { useEffect, useId, useRef, type ReactNode } from 'react';
import { Glass } from '@/glass';

/**
 * A modal on the native `<dialog>`: the browser traps focus, makes the page
 * behind it inert, closes on Escape and puts focus back where it was.
 * Clicking the dimmed backdrop closes it too.
 */
export function Dialog({
  open,
  onClose,
  title,
  description,
  children,
  wide = false,
  dismissable = true,
}: {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  description?: ReactNode;
  children: ReactNode;
  wide?: boolean;
  /** False while something is being saved: Escape and the backdrop do nothing. */
  dismissable?: boolean;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const descriptionId = useId();

  useEffect(() => {
    const element = dialog.current;
    if (!element || !open) return;
    // Put focus back where it was, whether the dialog closes or is taken away.
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (!element.open) element.showModal();
    return () => {
      if (element.open) element.close();
      previous?.focus({ preventScroll: true });
    };
  }, [open]);

  return (
    <dialog
      ref={dialog}
      aria-labelledby={titleId}
      aria-describedby={description ? descriptionId : undefined}
      onCancel={(event) => {
        // Escape: let the owner decide, so state and the element never disagree.
        event.preventDefault();
        if (dismissable) onClose();
      }}
      onClick={(event) => {
        if (dismissable && event.target === event.currentTarget) onClose();
      }}
      className="dialog m-auto max-h-[calc(100dvh-2rem)] w-[min(100%-1.5rem,var(--dialog-width))] overflow-visible bg-transparent p-0 text-ink"
      style={{ '--dialog-width': wide ? '44rem' : '28rem' } as React.CSSProperties}
    >
      {open && (
        // A long dialog scrolls inside the glass, not the glass itself, or the rim
        // light would scroll away with the content.
        <Glass
          variant="panel"
          className="flex max-h-[calc(100dvh-2rem)] flex-col overflow-hidden rounded-panel"
        >
          <div className="min-h-0 overflow-y-auto overscroll-contain p-6 sm:p-7">
            <div className="flex items-start justify-between gap-4">
              <div className="min-w-0">
                <h2 id={titleId} className="font-display text-2xl font-bold text-balance">
                  {title}
                </h2>
                {description && (
                  <p id={descriptionId} className="mt-1 text-sm text-ink-2">
                    {description}
                  </p>
                )}
              </div>
              {dismissable && (
                <button
                  type="button"
                  onClick={onClose}
                  aria-label="Đóng"
                  className="-mr-2 -mt-1 grid size-10 shrink-0 place-items-center rounded-full text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink"
                >
                  <X aria-hidden="true" className="size-5" />
                </button>
              )}
            </div>
            <div className="mt-5">{children}</div>
          </div>
        </Glass>
      )}
    </dialog>
  );
}
