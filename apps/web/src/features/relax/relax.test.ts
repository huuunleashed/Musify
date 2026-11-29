import { describe, expect, it } from 'vitest';
import {
  addWidget,
  change,
  fits,
  GRIDS,
  overlaps,
  presetLayout,
  PRESETS,
  sanitizeLayout,
  shapeOf,
  WIDGETS,
  type Placement,
  type Shape,
} from './layout';
import { lunarOf, toLunar, yearName } from './lunar';
import {
  breathAt,
  focusLengths,
  freshFocus,
  pauseFocus,
  remaining,
  startFocus,
  tickFocus,
} from './rhythm';

const SHAPES: Shape[] = ['wide', 'square', 'tall'];

describe('the widget grid', () => {
  it('reads the screen shape from its proportions', () => {
    expect(shapeOf(1440, 900)).toBe('wide');
    expect(shapeOf(1024, 900)).toBe('square');
    expect(shapeOf(390, 844)).toBe('tall');
  });

  it('ships presets that fit every shape without overlaps or undersized widgets', () => {
    for (const preset of PRESETS) {
      for (const shape of SHAPES) {
        const layout = presetLayout(preset.id, shape);
        expect(layout.length).toBeGreaterThan(0);
        layout.forEach((item, index) => {
          const { min } = WIDGETS[item.kind];
          expect(item.w, `${preset.id}/${shape}/${item.kind}`).toBeGreaterThanOrEqual(min.w);
          expect(item.h, `${preset.id}/${shape}/${item.kind}`).toBeGreaterThanOrEqual(min.h);
          expect(fits(layout, item, GRIDS[shape], item.id)).toBe(true);
          for (const other of layout.slice(index + 1)) expect(overlaps(item, other)).toBe(false);
        });
      }
    }
  });

  it('moves and resizes only into free cells, never under the minimum', () => {
    const layout = presetLayout('minimal', 'wide');
    const clock = layout.find((item) => item.kind === 'clock') as Placement;
    expect(change(layout, clock.id, { x: 3, y: 4 }, GRIDS.wide)).toBeNull(); // onto the player
    expect(change(layout, clock.id, { x: 9 }, GRIDS.wide)).toBeNull(); // off the edge
    const moved = change(layout, clock.id, { x: 0, y: 0 }, GRIDS.wide);
    expect(moved?.find((item) => item.id === clock.id)).toMatchObject({ x: 0, y: 0 });
    const shrunk = change(layout, clock.id, { w: 1, h: 0 }, GRIDS.wide);
    expect(shrunk?.find((item) => item.id === clock.id)).toMatchObject({ w: 2, h: 1 });
  });

  it('adds a widget where there is room, smaller when crowded, not at all when full', () => {
    let layout: Placement[] = [];
    layout = addWidget(layout, 'lyrics', 'tall', 'a') ?? [];
    expect(layout[0]).toMatchObject({ x: 0, y: 0, w: 4, h: 3 });
    for (const [index, id] of ['b', 'c'].entries()) {
      layout = addWidget(layout, 'lyrics', 'tall', id) ?? layout;
      expect(layout).toHaveLength(index + 2);
    }
    // Two rows left: a third lyrics widget comes in at its smallest height.
    expect(layout.at(-1)).toMatchObject({ y: 6, h: 2 });
    expect(addWidget(layout, 'player', 'tall', 'd')).toBeNull();
  });

  it('cleans stored layouts', () => {
    const stored = [
      { id: 'a', kind: 'clock', x: 0, y: 0, w: 3, h: 2, options: { face: 'analog', bad: 4 } },
      { id: 'b', kind: 'clock', x: 1, y: 1, w: 3, h: 2 }, // overlaps a
      { id: 'c', kind: 'radio', x: 6, y: 0, w: 3, h: 2 }, // no such widget
      { id: 'd', kind: 'player', x: 6, y: 0, w: 1, h: 1 }, // too small
      { id: 'a', kind: 'notes', x: 6, y: 4, w: 3, h: 3 }, // repeated id
      { id: 'e', kind: 'notes', x: 6, y: 4, w: 3, h: 3 },
    ];
    expect(sanitizeLayout(stored, 'wide')).toEqual([
      { id: 'a', kind: 'clock', x: 0, y: 0, w: 3, h: 2, options: { face: 'analog' } },
      { id: 'e', kind: 'notes', x: 6, y: 4, w: 3, h: 3, options: {} },
    ]);
    expect(sanitizeLayout('nope', 'wide')).toEqual([]);
  });
});

describe('the lunar calendar', () => {
  it('finds Tết', () => {
    expect(toLunar(10, 2, 2024)).toEqual({ day: 1, month: 1, year: 2024, leap: false });
    expect(toLunar(29, 1, 2025)).toEqual({ day: 1, month: 1, year: 2025, leap: false });
    expect(toLunar(17, 2, 2026)).toEqual({ day: 1, month: 1, year: 2026, leap: false });
    // The day before Tết is still the last month of the year before.
    expect(toLunar(16, 2, 2026)).toMatchObject({ month: 12, year: 2025 });
  });

  it('knows the leap months and the mid-autumn festival', () => {
    expect(toLunar(22, 3, 2023)).toEqual({ day: 1, month: 2, year: 2023, leap: true });
    expect(toLunar(25, 7, 2025)).toEqual({ day: 1, month: 6, year: 2025, leap: true });
    expect(toLunar(6, 10, 2025)).toEqual({ day: 15, month: 8, year: 2025, leap: false });
    expect(lunarOf(new Date(2025, 9, 6))).toMatchObject({ day: 15, month: 8 });
  });

  it('names the year', () => {
    expect(yearName(2026)).toBe('Bính Ngọ');
    expect(yearName(2025)).toBe('Ất Tỵ');
    expect(yearName(2024)).toBe('Giáp Thìn');
  });
});

describe('breathing and focus', () => {
  it('leads each breath, full at the top and small at the bottom', () => {
    expect(breathAt('calm', 0)).toMatchObject({ label: 'Hít vào', left: 4, fill: 0 });
    expect(breathAt('calm', 4000)).toMatchObject({ label: 'Thở ra', left: 6, fill: 1 });
    expect(breathAt('calm', 2000).fill).toBeCloseTo(0.5);
    expect(breathAt('box', 5000)).toMatchObject({ label: 'Giữ', fill: 1 });
    expect(breathAt('sleep', 19_000)).toMatchObject({ label: 'Hít vào', fill: 0 });
  });

  it('runs, pauses and moves between work and rest', () => {
    const lengths = focusLengths('25');
    expect(lengths).toEqual({ work: 25 * 60_000, rest: 5 * 60_000 });
    let state = startFocus(freshFocus(lengths), 0);
    expect(remaining(state, 60_000)).toBe(24 * 60_000);
    state = pauseFocus(state, 60_000);
    expect(remaining(state, 999_999)).toBe(24 * 60_000);
    state = startFocus(state, 100_000);
    state = tickFocus(state, lengths, 100_000 + 24 * 60_000);
    expect(state).toMatchObject({ phase: 'rest', done: 1 });
    expect(remaining(state, 100_000 + 24 * 60_000)).toBe(5 * 60_000);
    // Asleep for an hour: lands in the right phase, counting what passed.
    const later = tickFocus(state, lengths, 100_000 + 84 * 60_000);
    expect(later).toMatchObject({ phase: 'rest', done: 3 });
  });
});
