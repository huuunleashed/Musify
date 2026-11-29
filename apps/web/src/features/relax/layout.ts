import { LYRIC_FONTS } from '@/player/lyricFont';

/**
 * Relax mode's widget grid. Pure: the screen is a fixed grid of cells whose
 * count depends on its shape, and each widget takes a rectangle of cells. A
 * layout is kept per shape, so a phone held upright, a tablet and a wide
 * monitor each keep their own arrangement.
 */

export type WidgetKind =
  | 'clock'
  | 'player'
  | 'artwork'
  | 'waveform'
  | 'lyrics'
  | 'queue'
  | 'calendar'
  | 'notes'
  | 'focus'
  | 'breathe'
  | 'today';

export type Shape = 'wide' | 'square' | 'tall';

export interface Grid {
  cols: number;
  rows: number;
}

export const GRIDS: Record<Shape, Grid> = {
  wide: { cols: 12, rows: 8 },
  square: { cols: 8, rows: 8 },
  tall: { cols: 4, rows: 8 },
};

export interface Cells {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Placement extends Cells {
  id: string;
  kind: WidgetKind;
  /** The widget's own choices (a clock's time zone, a waveform's style). */
  options: Record<string, string>;
}

export const SHAPE_LABELS: Record<Shape, string> = {
  wide: 'màn hình ngang',
  square: 'màn hình vuông',
  tall: 'màn hình dọc',
};

/** Wider than 5:4 is wide, narrower than 4:5 is tall. */
export function shapeOf(width: number, height: number): Shape {
  const aspect = width / Math.max(1, height);
  if (aspect >= 1.25) return 'wide';
  if (aspect >= 0.8) return 'square';
  return 'tall';
}

interface Choice {
  value: string;
  label: string;
}

export interface WidgetOption {
  key: string;
  label: string;
  choices: readonly Choice[];
}

/** Every widget can sit on glass or straight on the backdrop. */
const SURFACE: WidgetOption = {
  key: 'surface',
  label: 'Nền',
  choices: [
    { value: 'glass', label: 'Kính' },
    { value: 'none', label: 'Không nền' },
  ],
};

export interface WidgetSpec {
  label: string;
  hint: string;
  min: { w: number; h: number };
  /** Size when added, per shape; shrunk towards `min` if the grid is full. */
  size: Record<Shape, { w: number; h: number }>;
  options: readonly WidgetOption[];
}

const sized = (wide: [number, number], square: [number, number], tall: [number, number]) => ({
  wide: { w: wide[0], h: wide[1] },
  square: { w: square[0], h: square[1] },
  tall: { w: tall[0], h: tall[1] },
});

export const WIDGETS: Record<WidgetKind, WidgetSpec> = {
  clock: {
    label: 'Đồng hồ',
    hint: 'Giờ, ngày và ngày âm lịch; chọn múi giờ khác để làm đồng hồ thế giới.',
    min: { w: 2, h: 1 },
    size: sized([3, 2], [4, 2], [4, 1]),
    options: [
      {
        key: 'face',
        label: 'Mặt đồng hồ',
        choices: [
          { value: 'digital', label: 'Số' },
          { value: 'thin', label: 'Mảnh' },
          { value: 'stacked', label: 'Xếp chồng' },
          { value: 'words', label: 'Bằng chữ' },
          { value: 'analog', label: 'Kim' },
          { value: 'rings', label: 'Vòng' },
        ],
      },
      {
        key: 'zone',
        label: 'Múi giờ',
        choices: [
          { value: 'local', label: 'Giờ máy' },
          { value: 'Asia/Ho_Chi_Minh', label: 'Việt Nam' },
          { value: 'Asia/Tokyo', label: 'Tokyo' },
          { value: 'Asia/Seoul', label: 'Seoul' },
          { value: 'Europe/London', label: 'London' },
          { value: 'Europe/Paris', label: 'Paris' },
          { value: 'America/New_York', label: 'New York' },
          { value: 'America/Los_Angeles', label: 'Los Angeles' },
          { value: 'Australia/Sydney', label: 'Sydney' },
        ],
      },
      SURFACE,
    ],
  },
  player: {
    label: 'Trình phát',
    hint: 'Bài đang phát, thanh thời gian và nút điều khiển; có kiểu gọn, ảnh bìa, đĩa than, chữ lớn.',
    min: { w: 3, h: 2 },
    size: sized([6, 2], [6, 2], [4, 2]),
    options: [
      {
        key: 'look',
        label: 'Kiểu',
        choices: [
          { value: 'full', label: 'Đầy đủ' },
          { value: 'compact', label: 'Gọn' },
          { value: 'cover', label: 'Ảnh bìa' },
          { value: 'vinyl', label: 'Đĩa than' },
          { value: 'type', label: 'Chữ lớn' },
        ],
      },
      SURFACE,
    ],
  },
  artwork: {
    label: 'Ảnh bìa',
    hint: 'Ảnh bìa bài đang phát, thật lớn.',
    min: { w: 2, h: 2 },
    size: sized([4, 4], [4, 4], [4, 3]),
    options: [],
  },
  waveform: {
    label: 'Sóng nhạc',
    hint: 'Âm thanh đang phát, vẽ thành sóng, dải lụa, quả cầu hoặc cột. Trên iPhone và iPad là nhịp mô phỏng, để nhạc vẫn phát khi khóa màn hình.',
    min: { w: 2, h: 1 },
    size: sized([6, 2], [8, 1], [4, 1]),
    options: [
      {
        key: 'style',
        label: 'Kiểu',
        choices: [
          { value: 'wave', label: 'Sóng' },
          { value: 'silk', label: 'Dải lụa' },
          { value: 'orb', label: 'Quả cầu' },
          { value: 'bars', label: 'Cột' },
          { value: 'mirror', label: 'Đối xứng' },
        ],
      },
      SURFACE,
    ],
  },
  lyrics: {
    label: 'Lời bài hát',
    hint: 'Lời chạy theo nhạc; chạm một dòng để tua tới đó.',
    min: { w: 3, h: 2 },
    size: sized([6, 4], [5, 4], [4, 3]),
    options: [
      {
        key: 'font',
        label: 'Phông chữ',
        choices: [
          { value: 'player', label: 'Như trình phát' },
          ...LYRIC_FONTS.map((face) => ({ value: face.value, label: face.label })),
        ],
      },
      SURFACE,
    ],
  },
  queue: {
    label: 'Hàng chờ',
    hint: 'Những bài sắp phát.',
    min: { w: 2, h: 2 },
    size: sized([3, 5], [3, 4], [4, 3]),
    options: [SURFACE],
  },
  calendar: {
    label: 'Lịch',
    hint: 'Lịch tháng, có ngày âm lịch.',
    min: { w: 2, h: 2 },
    size: sized([3, 3], [3, 4], [2, 2]),
    options: [SURFACE],
  },
  notes: {
    label: 'Ghi chú',
    hint: 'Ghi nhanh vài dòng. Không lưu lại: tải lại trang là mất.',
    min: { w: 2, h: 2 },
    size: sized([3, 3], [3, 3], [2, 2]),
    options: [SURFACE],
  },
  focus: {
    label: 'Hẹn giờ tập trung',
    hint: 'Làm việc rồi nghỉ, xen kẽ (Pomodoro).',
    min: { w: 2, h: 2 },
    size: sized([3, 3], [4, 2], [2, 2]),
    options: [
      {
        key: 'length',
        label: 'Thời lượng',
        choices: [
          { value: '25', label: '25 / 5 phút' },
          { value: '50', label: '50 / 10 phút' },
          { value: '15', label: '15 / 3 phút' },
        ],
      },
      SURFACE,
    ],
  },
  breathe: {
    label: 'Hít thở',
    hint: 'Một vòng tròn dẫn nhịp thở.',
    min: { w: 2, h: 2 },
    size: sized([4, 4], [4, 4], [4, 3]),
    options: [
      {
        key: 'pattern',
        label: 'Nhịp',
        choices: [
          { value: 'calm', label: 'Thư thái 4–6' },
          { value: 'box', label: 'Hộp 4–4–4–4' },
          { value: 'sleep', label: 'Dễ ngủ 4–7–8' },
        ],
      },
      SURFACE,
    ],
  },
  today: {
    label: 'Hôm nay',
    hint: 'Hôm nay bạn đã nghe bao lâu, bao nhiêu bài, nghe ai nhiều nhất.',
    min: { w: 2, h: 2 },
    size: sized([3, 3], [3, 3], [2, 2]),
    options: [SURFACE],
  },
};

export const WIDGET_KINDS = Object.keys(WIDGETS) as WidgetKind[];

/** At most this many widgets on one screen; beyond it nothing reads. */
export const MAX_WIDGETS = 16;

/** The choice a widget starts with: the first of each option. */
export function optionValue(placement: Pick<Placement, 'kind' | 'options'>, key: string): string {
  const option = WIDGETS[placement.kind].options.find((item) => item.key === key);
  const chosen = placement.options[key];
  if (option?.choices.some((choice) => choice.value === chosen)) return chosen as string;
  return option?.choices[0]?.value ?? '';
}

export function overlaps(a: Cells, b: Cells): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

export function inBounds(cells: Cells, grid: Grid): boolean {
  return (
    Number.isInteger(cells.x) &&
    Number.isInteger(cells.y) &&
    Number.isInteger(cells.w) &&
    Number.isInteger(cells.h) &&
    cells.x >= 0 &&
    cells.y >= 0 &&
    cells.w >= 1 &&
    cells.h >= 1 &&
    cells.x + cells.w <= grid.cols &&
    cells.y + cells.h <= grid.rows
  );
}

/** Whether `cells` can hold widget `id` (or a new one) without covering another. */
export function fits(
  layout: readonly Placement[],
  cells: Cells,
  grid: Grid,
  id: string | null = null,
): boolean {
  return (
    inBounds(cells, grid) && layout.every((other) => other.id === id || !overlaps(other, cells))
  );
}

/**
 * Moves or resizes one widget. The size never goes under the widget's minimum;
 * null when the new place is off the grid or taken.
 */
export function change(
  layout: readonly Placement[],
  id: string,
  to: Partial<Cells>,
  grid: Grid,
): Placement[] | null {
  const current = layout.find((item) => item.id === id);
  if (!current) return null;
  const { min } = WIDGETS[current.kind];
  const next = {
    ...current,
    ...to,
  };
  next.w = Math.max(min.w, next.w);
  next.h = Math.max(min.h, next.h);
  if (!fits(layout, next, grid, id)) return null;
  return layout.map((item) => (item.id === id ? next : item));
}

/** The first free w×h rectangle, reading left to right, top to bottom. */
export function findSpace(
  layout: readonly Placement[],
  w: number,
  h: number,
  grid: Grid,
): { x: number; y: number } | null {
  for (let y = 0; y + h <= grid.rows; y += 1) {
    for (let x = 0; x + w <= grid.cols; x += 1) {
      if (fits(layout, { x, y, w, h }, grid)) return { x, y };
    }
  }
  return null;
}

/**
 * Adds a widget at its usual size where there is room, smaller if the grid is
 * crowded. Null when not even its smallest size fits.
 */
export function addWidget(
  layout: readonly Placement[],
  kind: WidgetKind,
  shape: Shape,
  id: string,
): Placement[] | null {
  if (layout.length >= MAX_WIDGETS) return null;
  const grid = GRIDS[shape];
  const spec = WIDGETS[kind];
  const wanted = spec.size[shape];
  for (let h = Math.min(wanted.h, grid.rows); h >= spec.min.h; h -= 1) {
    for (let w = Math.min(wanted.w, grid.cols); w >= spec.min.w; w -= 1) {
      const spot = findSpace(layout, w, h, grid);
      if (spot) return [...layout, { id, kind, options: {}, ...spot, w, h }];
    }
  }
  return null;
}

const isKind = (value: unknown): value is WidgetKind =>
  typeof value === 'string' && value in WIDGETS;

/**
 * A layout read back from storage, cleaned: unknown widgets, bad numbers,
 * widgets smaller than they may be and ones that would overlap are dropped.
 */
export function sanitizeLayout(raw: unknown, shape: Shape): Placement[] {
  if (!Array.isArray(raw)) return [];
  const grid = GRIDS[shape];
  const kept: Placement[] = [];
  const ids = new Set<string>();
  for (const item of raw as unknown[]) {
    if (kept.length >= MAX_WIDGETS) break;
    if (typeof item !== 'object' || item === null) continue;
    const entry = item as Record<string, unknown>;
    const { id, kind, x, y, w, h } = entry;
    if (typeof id !== 'string' || !id || ids.has(id) || !isKind(kind)) continue;
    if (![x, y, w, h].every((value) => typeof value === 'number')) continue;
    const cells = { x: x as number, y: y as number, w: w as number, h: h as number };
    const { min } = WIDGETS[kind];
    if (cells.w < min.w || cells.h < min.h || !fits(kept, cells, grid)) continue;
    const options: Record<string, string> = {};
    if (typeof entry.options === 'object' && entry.options !== null) {
      for (const [key, value] of Object.entries(entry.options as Record<string, unknown>)) {
        if (typeof value === 'string') options[key] = value;
      }
    }
    ids.add(id);
    kept.push({ id, kind, options, ...cells });
  }
  return kept;
}

type Spot = [WidgetKind, number, number, number, number, Record<string, string>?];

export interface Preset {
  id: string;
  label: string;
  hint: string;
  layouts: Record<Shape, readonly Spot[]>;
}

export const PRESETS: readonly Preset[] = [
  {
    id: 'desk',
    label: 'Bàn làm việc',
    hint: 'Đồng hồ, lịch, lời bài hát, hàng chờ và hẹn giờ tập trung.',
    layouts: {
      wide: [
        ['clock', 0, 0, 3, 2],
        ['calendar', 0, 2, 3, 3],
        ['notes', 0, 5, 3, 3],
        ['player', 3, 0, 6, 2],
        ['lyrics', 3, 2, 6, 4],
        ['waveform', 3, 6, 6, 2],
        ['focus', 9, 0, 3, 3],
        ['queue', 9, 3, 3, 5],
      ],
      square: [
        ['clock', 0, 0, 4, 2],
        ['focus', 4, 0, 4, 2],
        ['player', 0, 2, 8, 2],
        ['lyrics', 0, 4, 5, 4],
        ['calendar', 5, 4, 3, 4],
      ],
      tall: [
        ['clock', 0, 0, 4, 1],
        ['player', 0, 1, 4, 2],
        ['lyrics', 0, 3, 4, 3],
        ['focus', 0, 6, 2, 2],
        ['calendar', 2, 6, 2, 2],
      ],
    },
  },
  {
    id: 'focus',
    label: 'Chỉ có nhạc',
    hint: 'Ảnh bìa lớn ở giữa, trình phát và sóng nhạc bên dưới.',
    layouts: {
      wide: [
        ['clock', 0, 0, 3, 2, { surface: 'none' }],
        ['artwork', 4, 0, 4, 5],
        ['player', 3, 5, 6, 2],
        ['waveform', 3, 7, 6, 1, { surface: 'none' }],
      ],
      square: [
        ['clock', 2, 0, 4, 1, { surface: 'none' }],
        ['artwork', 2, 1, 4, 4],
        ['player', 1, 5, 6, 2],
        ['waveform', 1, 7, 6, 1, { surface: 'none' }],
      ],
      tall: [
        ['clock', 0, 0, 4, 1, { surface: 'none' }],
        ['artwork', 0, 1, 4, 3],
        ['player', 0, 4, 4, 2],
        ['waveform', 0, 6, 4, 2, { surface: 'none' }],
      ],
    },
  },
  {
    id: 'calm',
    label: 'Hít thở',
    hint: 'Vòng tròn dẫn nhịp thở giữa màn hình, nhạc chạy êm phía dưới.',
    layouts: {
      wide: [
        ['clock', 0, 0, 3, 2, { surface: 'none' }],
        ['breathe', 4, 1, 4, 4, { surface: 'none' }],
        ['player', 9, 0, 3, 2],
        ['waveform', 0, 6, 12, 2, { surface: 'none', style: 'mirror' }],
      ],
      square: [
        ['clock', 0, 0, 8, 1, { surface: 'none' }],
        ['breathe', 2, 1, 4, 4, { surface: 'none' }],
        ['player', 1, 5, 6, 2],
        ['waveform', 0, 7, 8, 1, { surface: 'none', style: 'mirror' }],
      ],
      tall: [
        ['clock', 0, 0, 4, 1, { surface: 'none' }],
        ['breathe', 0, 1, 4, 4, { surface: 'none' }],
        ['player', 0, 5, 4, 2],
        ['waveform', 0, 7, 4, 1, { surface: 'none', style: 'mirror' }],
      ],
    },
  },
  {
    id: 'minimal',
    label: 'Tối giản',
    hint: 'Một chiếc đồng hồ lớn và trình phát.',
    layouts: {
      wide: [
        ['clock', 2, 1, 8, 4, { surface: 'none' }],
        ['player', 3, 6, 6, 2],
      ],
      square: [
        ['clock', 1, 1, 6, 4, { surface: 'none' }],
        ['player', 1, 6, 6, 2],
      ],
      tall: [
        ['clock', 0, 1, 4, 3, { surface: 'none' }],
        ['player', 0, 5, 4, 2],
      ],
    },
  },
];

export const DEFAULT_PRESET = 'desk';

/** A preset's arrangement for one shape, with fresh ids. */
export function presetLayout(presetId: string, shape: Shape): Placement[] {
  const preset = PRESETS.find((item) => item.id === presetId) ?? PRESETS[0];
  if (!preset) return [];
  return preset.layouts[shape].map(([kind, x, y, w, h, options = {}], index) => ({
    id: `${preset.id}-${kind}-${index}`,
    kind,
    x,
    y,
    w,
    h,
    options: { ...options },
  }));
}
