import { useEffect, useState } from 'react';
import type { Placement } from './layout';

/** A widget's size on screen, in CSS pixels. */
export interface Box {
  width: number;
  height: number;
}

export interface WidgetProps {
  placement: Placement;
  box: Box;
}

/** The time, updated on each whole `stepMs` (each second, each minute). */
export function useNow(stepMs = 1000): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    let timer = 0;
    const schedule = () => {
      timer = window.setTimeout(
        () => {
          setNow(Date.now());
          schedule();
        },
        stepMs - (Date.now() % stepMs) + 5,
      );
    };
    schedule();
    return () => window.clearTimeout(timer);
  }, [stepMs]);
  return now;
}

const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

/** A font size that grows with the widget, between two bounds. */
export function fluid(box: Box, perWidth: number, perHeight: number, low: number, high: number) {
  return clamp(Math.min(box.width * perWidth, box.height * perHeight), low, high);
}

/** A widget's empty state: one quiet line in the middle. */
export function Quiet({ children }: { children: string }) {
  return (
    <p className="grid h-full place-items-center px-4 text-center text-sm text-ink-2">{children}</p>
  );
}
