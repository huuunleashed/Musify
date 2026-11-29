/**
 * What relax mode looks like on this device: a layout per screen shape and the
 * backdrop behind it. Per device on purpose (a phone and a monitor want different
 * arrangements), so it is kept in localStorage and not synced to the account.
 */

import { create } from 'zustand';
import { DEFAULT_PRESET, presetLayout, sanitizeLayout, type Placement, type Shape } from './layout';

export type RelaxBackdrop = 'player' | 'app';

const STORAGE_KEY = 'musify.relax.v1';

interface Stored {
  layouts: Partial<Record<Shape, Placement[]>>;
  backdrop: RelaxBackdrop;
}

function load(): Stored {
  try {
    const raw = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? 'null') as unknown;
    if (typeof raw !== 'object' || raw === null) return { layouts: {}, backdrop: 'player' };
    const entry = raw as Record<string, unknown>;
    const layouts: Partial<Record<Shape, Placement[]>> = {};
    const stored = (entry.layouts ?? {}) as Record<string, unknown>;
    for (const shape of ['wide', 'square', 'tall'] as const) {
      if (shape in stored) layouts[shape] = sanitizeLayout(stored[shape], shape);
    }
    return { layouts, backdrop: entry.backdrop === 'app' ? 'app' : 'player' };
  } catch {
    return { layouts: {}, backdrop: 'player' };
  }
}

function save(state: Stored): void {
  try {
    window.localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ layouts: state.layouts, backdrop: state.backdrop }),
    );
  } catch {
    // Storage blocked: the layout lasts for this visit.
  }
}

interface RelaxLayoutState extends Stored {
  setLayout: (shape: Shape, layout: Placement[]) => void;
  applyPreset: (shape: Shape, preset: string) => void;
  setOption: (shape: Shape, id: string, key: string, value: string) => void;
  setBackdrop: (backdrop: RelaxBackdrop) => void;
}

export const useRelaxLayout = create<RelaxLayoutState>((set, get) => {
  const commit = (change: Partial<Stored>) => {
    set(change);
    save(get());
  };
  return {
    ...load(),
    setLayout: (shape, layout) => commit({ layouts: { ...get().layouts, [shape]: layout } }),
    applyPreset: (shape, preset) =>
      commit({ layouts: { ...get().layouts, [shape]: presetLayout(preset, shape) } }),
    setOption: (shape, id, key, value) => {
      const layout = get().layouts[shape] ?? presetLayout(DEFAULT_PRESET, shape);
      commit({
        layouts: {
          ...get().layouts,
          [shape]: layout.map((item) =>
            item.id === id ? { ...item, options: { ...item.options, [key]: value } } : item,
          ),
        },
      });
    },
    setBackdrop: (backdrop) => commit({ backdrop }),
  };
});

/** The layout for a shape: the listener's own, or the default preset until they make one. */
export function layoutFor(state: Pick<Stored, 'layouts'>, shape: Shape): Placement[] {
  return state.layouts[shape] ?? presetLayout(DEFAULT_PRESET, shape);
}

/**
 * Notes typed into the notes widgets, by widget. Memory only, as the widget
 * says: kept while the tab is open, gone on reload.
 */
export const useNotes = create<{
  text: Record<string, string>;
  write: (id: string, text: string) => void;
}>((set, get) => ({
  text: {},
  write: (id, text) => set({ text: { ...get().text, [id]: text } }),
}));
