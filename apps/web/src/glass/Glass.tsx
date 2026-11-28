import {
  useCallback,
  useSyncExternalStore,
  type ComponentPropsWithRef,
  type ElementType,
  type ReactNode,
  type Ref,
} from 'react';
import { attachGlass, type GlassOptics } from './engine';
import {
  getGlassMode,
  getGlassSettings,
  subscribeGlassMode,
  subscribeGlassSettings,
  type GlassMode,
  type GlassSettings,
} from './mode';

export type GlassVariant = 'regular' | 'clear' | 'tinted' | 'sunken' | 'panel';

function assignRef(ref: Ref<HTMLElement> | undefined, value: HTMLElement | null): void {
  if (typeof ref === 'function') ref(value);
  else if (ref) ref.current = value;
}

/**
 * Ref callback that turns the element it is given into Liquid Glass.
 * Optics are compared by value, so passing an inline object is fine.
 */
export function useLiquidGlass(optics?: Partial<GlassOptics>, forwarded?: Ref<HTMLElement>) {
  const key = optics ? JSON.stringify(optics) : '';
  return useCallback(
    (element: HTMLElement | null) => {
      if (!element) return;
      const handle = attachGlass(
        element,
        key ? (JSON.parse(key) as Partial<GlassOptics>) : undefined,
      );
      assignRef(forwarded, element);
      return () => {
        handle.destroy();
        assignRef(forwarded, null);
      };
    },
    [key, forwarded],
  );
}

/** The user's glass settings, re-rendering when they change. */
export function useGlassSettings(): GlassSettings {
  return useSyncExternalStore(subscribeGlassSettings, getGlassSettings);
}

/** The glass tier currently in effect, re-rendering when it changes. */
export function useGlassMode(): GlassMode {
  return useSyncExternalStore(subscribeGlassMode, getGlassMode);
}

type GlassTag = 'div' | 'nav' | 'header' | 'aside' | 'section' | 'footer' | 'button' | 'a' | 'form';

type GlassProps<T extends GlassTag> = {
  as?: T;
  variant?: GlassVariant;
  optics?: Partial<GlassOptics>;
  className?: string;
  children?: ReactNode;
  ref?: Ref<HTMLElement>;
} & Omit<ComponentPropsWithRef<T>, 'ref' | 'className' | 'children'>;

/** A surface made of Liquid Glass. Shape comes from its own border-radius. */
export function Glass<T extends GlassTag = 'div'>({
  as,
  variant = 'regular',
  optics,
  className,
  children,
  ref,
  ...rest
}: GlassProps<T>) {
  const glassRef = useLiquidGlass(optics, ref);
  const Tag = (as ?? 'div') as ElementType;
  return (
    <Tag
      ref={glassRef}
      data-lg-variant={variant}
      className={className ? `lg ${className}` : 'lg'}
      {...rest}
    >
      {children}
    </Tag>
  );
}
