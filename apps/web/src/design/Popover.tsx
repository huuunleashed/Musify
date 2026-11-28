import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from 'react';
import { createPortal } from 'react-dom';
import { Glass } from '@/glass';

/** Where a popover hangs relative to the viewport, in px. Exactly one of top/bottom is set. */
export interface Placement {
  top?: number;
  bottom?: number;
  right: number;
}

const GAP = 8;

/**
 * Hangs the panel under the trigger, right edges aligned; over it when the
 * trigger sits in the lower part of the viewport, where there is more room above.
 */
export function placementFor(
  trigger: { top: number; bottom: number; right: number },
  viewport: { width: number; height: number },
): Placement {
  const right = Math.max(GAP, viewport.width - trigger.right);
  return trigger.bottom > viewport.height * 0.6
    ? { bottom: viewport.height - trigger.top + GAP, right }
    : { top: trigger.bottom + GAP, right };
}

/** State for one popover: spread `toggle` on the trigger, pass the rest to `<Popover>`. */
export function usePopover() {
  const [placement, setPlacement] = useState<Placement | null>(null);
  const trigger = useRef<HTMLElement | null>(null);

  const toggle = (event: MouseEvent<HTMLElement>) => {
    // Read the element now: `currentTarget` is cleared when the handler returns,
    // and the state updater below runs after that.
    const element = event.currentTarget;
    trigger.current = element;
    const next = placementFor(element.getBoundingClientRect(), {
      width: window.innerWidth,
      height: window.innerHeight,
    });
    setPlacement((current) => (current ? null : next));
  };

  return { open: placement !== null, placement, trigger, toggle, close: () => setPlacement(null) };
}

interface PopoverProps {
  placement: Placement | null;
  trigger: RefObject<HTMLElement | null>;
  onClose: () => void;
  label: string;
  /** `menu` for a list of actions; `dialog` when the panel holds a form. */
  role?: 'menu' | 'dialog';
  /** Room for reading (a list of messages) rather than a column of actions. */
  wide?: boolean;
  children: ReactNode;
}

/**
 * A glass menu. Anchored to its trigger on wide screens; a sheet along the
 * bottom edge on phones, where an anchored box would be cramped and far from
 * the thumb.
 */
export function Popover({
  placement,
  trigger,
  onClose,
  label,
  role = 'menu',
  wide = false,
  children,
}: PopoverProps) {
  const panel = useRef<HTMLElement | null>(null);
  const open = placement !== null;

  useEffect(() => {
    if (!open) return;
    const opener = trigger.current;
    panel.current?.querySelector<HTMLElement>('button, [href], input')?.focus();

    const onPointer = (event: PointerEvent) => {
      if (!(event.target instanceof Node)) return;
      if (panel.current?.contains(event.target) || opener?.contains(event.target)) return;
      onClose();
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        onClose();
        return;
      }
      // Arrow keys walk the actions, as in a native menu.
      const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
      const items = [...(panel.current?.querySelectorAll<HTMLElement>('[role=menuitem]') ?? [])];
      if (items.length === 0) return;
      let target: HTMLElement | undefined;
      if (step !== 0) {
        const index = items.findIndex((item) => item === document.activeElement);
        target = items[(index + step + items.length) % items.length];
      } else if (event.key === 'Home') target = items[0];
      else if (event.key === 'End') target = items.at(-1);
      if (target) {
        event.preventDefault();
        target.focus();
      }
    };
    window.addEventListener('pointerdown', onPointer);
    window.addEventListener('keydown', onKey, true);
    // A scroll would leave the anchored panel behind its trigger.
    window.addEventListener('scroll', onClose, { passive: true, once: true });
    return () => {
      window.removeEventListener('pointerdown', onPointer);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('scroll', onClose);
      opener?.focus({ preventScroll: true });
    };
  }, [open, onClose, trigger]);

  if (!placement) return null;

  const anchor = {
    '--pop-top': placement.top === undefined ? 'auto' : `${placement.top}px`,
    '--pop-bottom': placement.bottom === undefined ? 'auto' : `${placement.bottom}px`,
    '--pop-right': `${placement.right}px`,
  } as CSSProperties;

  // Portalled: inside another glass surface it would only see that surface behind it.
  return createPortal(
    <Glass
      as="section"
      variant="panel"
      role={role}
      aria-label={label}
      ref={(node: HTMLElement | null) => {
        panel.current = node;
      }}
      style={anchor}
      className={`fixed z-[60] rounded-3xl p-2 max-sm:inset-x-2 max-sm:bottom-[max(0.5rem,env(safe-area-inset-bottom))] sm:bottom-(--pop-bottom) sm:right-(--pop-right) sm:top-(--pop-top) ${wide ? 'sm:w-[23rem]' : 'sm:w-64'}`}
    >
      {children}
    </Glass>,
    document.body,
  );
}

interface MenuItemProps {
  icon?: ReactNode;
  children: ReactNode;
  onSelect: () => void;
  danger?: boolean;
}

export function MenuItem({ icon, children, onSelect, danger = false }: MenuItemProps) {
  return (
    <button
      type="button"
      role="menuitem"
      onClick={onSelect}
      className={`flex min-h-11 w-full items-center gap-3 rounded-2xl px-3 text-left text-sm font-medium transition-colors hover:bg-wash-strong ${
        danger ? 'text-danger' : 'text-ink'
      }`}
    >
      <span aria-hidden="true" className="grid size-5 shrink-0 place-items-center text-ink-2">
        {icon}
      </span>
      <span className="min-w-0 truncate">{children}</span>
    </button>
  );
}
