import {
  AudioWaveform,
  CalendarDays,
  ChartColumn,
  Check,
  CirclePlay,
  Clock,
  Image as ImageIcon,
  ListMusic,
  MicVocal,
  StickyNote,
  Timer,
  Wind,
  LayoutDashboard,
  LayoutTemplate,
  Maximize2,
  Palette,
  Plus,
  Settings2,
  X,
} from 'lucide-react';
import { motion } from 'motion/react';
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ComponentType,
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
} from 'react';
import { Popover, usePopover } from '@/design/Popover';
import { originOf } from '@/design/reveal';
import { useRelax } from '@/design/relax';
import { Segmented } from '@/design/Segmented';
import { Glass } from '@/glass';
import { PlayerBackdrop } from '@/player/PlayerBackdrop';
import { usePlayer } from '@/player/store';
import {
  addWidget,
  change,
  fits,
  GRIDS,
  optionValue,
  PRESETS,
  SHAPE_LABELS,
  shapeOf,
  WIDGET_KINDS,
  WIDGETS,
  type Cells,
  type Grid,
  type Placement,
  type Shape,
  type WidgetKind,
} from './layout';
import {
  ArtworkWidget,
  LyricsWidget,
  PlayerWidget,
  QueueWidget,
  TodayWidget,
  WaveformWidget,
} from './MusicWidgets';
import { layoutFor, useRelaxLayout } from './store';
import {
  BreatheWidget,
  CalendarWidget,
  ClockWidget,
  FocusWidget,
  NotesWidget,
} from './TimeWidgets';
import type { Box, WidgetProps } from './widgetKit';
import './relax.css';

const VIEWS: Record<WidgetKind, ComponentType<WidgetProps>> = {
  clock: ClockWidget,
  player: PlayerWidget,
  artwork: ArtworkWidget,
  waveform: WaveformWidget,
  lyrics: LyricsWidget,
  queue: QueueWidget,
  calendar: CalendarWidget,
  notes: NotesWidget,
  focus: FocusWidget,
  breathe: BreatheWidget,
  today: TodayWidget,
};

const ICONS: Record<WidgetKind, ComponentType<{ className?: string }>> = {
  clock: Clock,
  player: CirclePlay,
  artwork: ImageIcon,
  waveform: AudioWaveform,
  lyrics: MicVocal,
  queue: ListMusic,
  calendar: CalendarDays,
  notes: StickyNote,
  focus: Timer,
  breathe: Wind,
  today: ChartColumn,
};

/** How long the screen stays still before the toolbar slides away and the pointer hides. */
const IDLE_MS = 3500;
const GAP = 14;

function useShape(): Shape {
  const read = () => shapeOf(window.innerWidth, window.innerHeight);
  const [shape, setShape] = useState(read);
  useEffect(() => {
    const onResize = () => setShape(read());
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);
  return shape;
}

function useBox(): [(node: HTMLElement | null) => void, Box] {
  const [box, setBox] = useState<Box>({ width: 0, height: 0 });
  const observer = useRef<ResizeObserver | null>(null);
  const ref = useCallback((node: HTMLElement | null) => {
    observer.current?.disconnect();
    if (!node) return;
    observer.current = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const { width, height } = entry.contentRect;
      setBox((current) =>
        Math.abs(current.width - width) < 0.5 && Math.abs(current.height - height) < 0.5
          ? current
          : { width, height },
      );
    });
    observer.current.observe(node);
  }, []);
  return [ref, box];
}

/** Hides the pointer and the toolbar while nothing moves. */
function useIdle(enabled: boolean): boolean {
  const [idle, setIdle] = useState(false);
  useEffect(() => {
    if (!enabled) return;
    let timer = window.setTimeout(() => setIdle(true), IDLE_MS);
    const wake = () => {
      setIdle(false);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setIdle(true), IDLE_MS);
    };
    const events = ['pointermove', 'pointerdown', 'keydown', 'wheel', 'touchstart'] as const;
    for (const name of events) window.addEventListener(name, wake, { passive: true });
    return () => {
      window.clearTimeout(timer);
      for (const name of events) window.removeEventListener(name, wake);
      setIdle(false);
    };
  }, [enabled]);
  useEffect(() => {
    if (idle && enabled) document.documentElement.dataset.relaxIdle = '';
    else delete document.documentElement.dataset.relaxIdle;
  }, [idle, enabled]);
  return idle && enabled;
}

const area = (cells: Cells): CSSProperties => ({
  gridColumn: `${cells.x + 1} / span ${cells.w}`,
  gridRow: `${cells.y + 1} / span ${cells.h}`,
});

function OptionsButton({
  placement,
  onChange,
}: {
  placement: Placement;
  onChange: (key: string, value: string) => void;
}) {
  const popover = usePopover();
  const spec = WIDGETS[placement.kind];
  if (spec.options.length === 0) return null;
  return (
    <>
      <button
        type="button"
        onClick={popover.toggle}
        aria-expanded={popover.open}
        aria-label={`Tùy chỉnh ${spec.label}`}
        className="grid size-9 place-items-center rounded-full bg-canvas/80 text-ink shadow-sm hover:bg-canvas"
      >
        <Settings2 aria-hidden="true" className="size-4" />
      </button>
      <Popover
        placement={popover.placement}
        trigger={popover.trigger}
        onClose={popover.close}
        label={`Tùy chỉnh ${spec.label}`}
        role="dialog"
        wide
      >
        <div className="space-y-3 p-2">
          <p className="text-sm font-semibold">{spec.label}</p>
          {spec.options.map((option) =>
            option.choices.length > 6 ? (
              <label key={option.key} className="block">
                <span className="text-xs text-ink-2">{option.label}</span>
                <select
                  value={optionValue(placement, option.key)}
                  onChange={(event) => onChange(option.key, event.target.value)}
                  className="mt-1.5 block h-10 w-full rounded-full bg-wash px-4 text-sm font-medium"
                >
                  {option.choices.map((choice) => (
                    <option key={choice.value} value={choice.value}>
                      {choice.label}
                    </option>
                  ))}
                </select>
              </label>
            ) : option.choices.length > 3 ? (
              <fieldset key={option.key}>
                <legend className="text-xs text-ink-2">{option.label}</legend>
                <div className="mt-1.5 grid grid-cols-3 gap-1.5">
                  {option.choices.map((choice) => (
                    <button
                      key={choice.value}
                      type="button"
                      aria-pressed={optionValue(placement, option.key) === choice.value}
                      onClick={() => onChange(option.key, choice.value)}
                      className="min-h-10 rounded-2xl bg-wash px-2 text-sm font-medium transition-colors hover:bg-wash-strong aria-pressed:bg-ink aria-pressed:text-on-ink"
                    >
                      {choice.label}
                    </button>
                  ))}
                </div>
              </fieldset>
            ) : (
              <Segmented
                key={option.key}
                label={option.label}
                value={optionValue(placement, option.key)}
                options={option.choices}
                onChange={(value) => onChange(option.key, value)}
              />
            ),
          )}
        </div>
      </Popover>
    </>
  );
}

interface Drag {
  id: string;
  mode: 'move' | 'resize';
  pointer: number;
  startX: number;
  startY: number;
  /** Cell offset of the grab point inside the widget. */
  grabX: number;
  grabY: number;
}

interface FrameProps {
  placement: Placement;
  editing: boolean;
  /** The pointer's travel while this widget is being moved. */
  offset: { x: number; y: number } | null;
  onPointerDown: (
    event: PointerEvent<HTMLElement>,
    placement: Placement,
    mode: Drag['mode'],
  ) => void;
  onKey: (event: KeyboardEvent<HTMLElement>, placement: Placement) => void;
  onRemove: (placement: Placement) => void;
  onOption: (placement: Placement, key: string, value: string) => void;
}

function Frame({
  placement,
  editing,
  offset,
  onPointerDown,
  onKey,
  onRemove,
  onOption,
}: FrameProps) {
  const [measure, box] = useBox();
  const spec = WIDGETS[placement.kind];
  const View = VIEWS[placement.kind];
  const glass =
    spec.options.some((option) => option.key === 'surface') &&
    optionValue(placement, 'surface') === 'glass';
  const style: CSSProperties = {
    ...area(placement),
    ...(offset ? { translate: `${offset.x}px ${offset.y}px`, zIndex: 5 } : null),
  };
  const className = `relax-widget relative min-h-0 min-w-0 rounded-[1.75rem] ${glass ? '' : 'relax-bare'} ${
    offset ? 'relax-lifted' : ''
  }`;

  const inner = (
    <>
      <div
        ref={measure}
        className="absolute inset-0 overflow-hidden rounded-[inherit]"
        inert={editing}
      >
        {box.width > 0 && <View placement={placement} box={box} />}
      </div>
      {editing && (
        <div className="relax-edit absolute inset-0 rounded-[inherit]">
          <button
            type="button"
            onPointerDown={(event) => onPointerDown(event, placement, 'move')}
            onKeyDown={(event) => onKey(event, placement)}
            aria-label={`${spec.label}: cột ${placement.x + 1}, hàng ${placement.y + 1}, rộng ${placement.w}, cao ${placement.h}`}
            aria-describedby="relax-edit-help"
            className="absolute inset-0 cursor-grab touch-none rounded-[inherit] active:cursor-grabbing"
          />
          <span className="pointer-events-none absolute left-3 top-3 rounded-full bg-canvas/80 px-3 py-1 text-xs font-semibold text-ink shadow-sm">
            {spec.label}
          </span>
          <div className="absolute right-2 top-2 flex gap-1.5">
            <OptionsButton
              placement={placement}
              onChange={(key, value) => onOption(placement, key, value)}
            />
            <button
              type="button"
              onClick={() => onRemove(placement)}
              aria-label={`Gỡ ${spec.label}`}
              className="grid size-9 place-items-center rounded-full bg-canvas/80 text-ink shadow-sm hover:bg-danger hover:text-on-ink"
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          </div>
          <span
            aria-hidden="true"
            onPointerDown={(event) => onPointerDown(event, placement, 'resize')}
            className="relax-resize absolute bottom-1 right-1 size-8 cursor-nwse-resize touch-none"
          />
        </div>
      )}
    </>
  );

  return glass ? (
    <Glass
      optics={{ bezel: 22, refraction: 36, dispersion: 0 }}
      className={className}
      style={style}
    >
      {inner}
    </Glass>
  ) : (
    <div className={className} style={style}>
      {inner}
    </div>
  );
}

function Toolbar({
  editing,
  setEditing,
  shape,
  layout,
  onAdd,
  onPreset,
  hidden,
}: {
  editing: boolean;
  setEditing: (editing: boolean) => void;
  shape: Shape;
  layout: Placement[];
  onAdd: (kind: WidgetKind) => void;
  onPreset: (preset: string) => void;
  hidden: boolean;
}) {
  const leave = useRelax((state) => state.leave);
  const backdrop = useRelaxLayout((state) => state.backdrop);
  const setBackdrop = useRelaxLayout((state) => state.setBackdrop);
  const hasTrack = usePlayer((state) => state.current !== null);
  const setExpanded = usePlayer((state) => state.setExpanded);
  const adding = usePopover();
  const presets = usePopover();
  const button =
    'flex h-10 items-center gap-2 rounded-full px-3.5 text-sm font-semibold transition-colors hover:bg-wash';

  return (
    // Moved, never faded: it is glass.
    <motion.div
      initial={{ y: -96 }}
      animate={{ y: hidden ? -96 : 0 }}
      transition={{ type: 'spring', stiffness: 320, damping: 32 }}
      className={`fixed top-[max(0.75rem,env(safe-area-inset-top))] z-10 ${
        editing
          ? 'inset-x-0 flex justify-center px-3'
          : 'right-[max(0.75rem,env(safe-area-inset-right))] md:right-5'
      }`}
    >
      {/* The glass stays put and a layer inside scrolls (see ChartsPage's RegionSwitch). */}
      <Glass className="flex max-w-full rounded-full p-1">
        <div className="scrollbar-none flex min-w-0 items-center gap-0.5 overflow-x-auto rounded-full">
          {editing ? (
            <>
              <button
                type="button"
                onClick={adding.toggle}
                aria-expanded={adding.open}
                className={button}
              >
                <Plus aria-hidden="true" className="size-4" />
                <span className="max-sm:sr-only">Thêm tiện ích</span>
              </button>
              <button
                type="button"
                onClick={presets.toggle}
                aria-expanded={presets.open}
                className={button}
              >
                <LayoutTemplate aria-hidden="true" className="size-4" />
                <span className="max-sm:sr-only">Bố cục mẫu</span>
              </button>
              <span className="whitespace-nowrap px-2 text-xs text-ink-2 max-lg:hidden">
                Kéo để di chuyển · kéo góc để đổi cỡ
              </span>
              <button
                type="button"
                onClick={() => setEditing(false)}
                className="flex h-10 items-center gap-2 rounded-full bg-ink px-4 text-sm font-semibold text-on-ink"
              >
                <Check aria-hidden="true" className="size-4" />
                Xong
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                onClick={() => setEditing(true)}
                aria-label="Sắp xếp tiện ích"
                title="Sắp xếp tiện ích"
                className={button}
              >
                <LayoutDashboard aria-hidden="true" className="size-4" />
                <span className="max-md:sr-only">Sắp xếp</span>
              </button>
              <button
                type="button"
                onClick={() => setBackdrop(backdrop === 'player' ? 'app' : 'player')}
                aria-pressed={backdrop === 'player'}
                aria-label="Nền đổi màu theo bài hát"
                title={backdrop === 'player' ? 'Nền theo bài hát' : 'Nền ứng dụng'}
                className={`${button} aria-pressed:text-accent`}
              >
                <Palette aria-hidden="true" className="size-4" />
              </button>
              {hasTrack && (
                <button
                  type="button"
                  onClick={() => setExpanded(true)}
                  aria-label="Mở trình phát"
                  title="Mở trình phát"
                  className={`${button} max-sm:hidden`}
                >
                  <Maximize2 aria-hidden="true" className="size-4" />
                </button>
              )}
              <button
                type="button"
                onClick={(event) => leave({ origin: originOf(event) })}
                className="flex h-10 items-center gap-2 rounded-full bg-ink px-4 text-sm font-semibold text-on-ink"
              >
                <X aria-hidden="true" className="size-4" />
                Thoát
              </button>
            </>
          )}
        </div>
      </Glass>

      <Popover
        placement={adding.placement}
        trigger={adding.trigger}
        onClose={adding.close}
        label="Thêm tiện ích"
        wide
      >
        <div className="scrollbar-none grid max-h-[min(34rem,70vh)] gap-0.5 overflow-y-auto">
          {WIDGET_KINDS.map((kind) => {
            const Icon = ICONS[kind];
            return (
              <button
                key={kind}
                type="button"
                role="menuitem"
                onClick={() => {
                  adding.close();
                  onAdd(kind);
                }}
                className="grid grid-cols-[2.25rem_minmax(0,1fr)] items-start gap-3 rounded-2xl p-2 text-left transition-colors hover:bg-wash-strong"
              >
                <span
                  aria-hidden="true"
                  className="grid size-9 place-items-center rounded-xl bg-wash text-ink-2"
                >
                  <Icon className="size-4" />
                </span>
                <span>
                  <span className="block text-sm font-semibold">{WIDGETS[kind].label}</span>
                  <span className="block text-xs leading-snug text-ink-2">
                    {WIDGETS[kind].hint}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
      </Popover>
      <Popover
        placement={presets.placement}
        trigger={presets.trigger}
        onClose={presets.close}
        label="Bố cục mẫu"
        wide
      >
        <div className="grid gap-0.5">
          {PRESETS.map((preset) => (
            <button
              key={preset.id}
              type="button"
              role="menuitem"
              onClick={() => {
                presets.close();
                onPreset(preset.id);
              }}
              className="rounded-2xl p-2.5 text-left transition-colors hover:bg-wash-strong"
            >
              <span className="block text-sm font-semibold">{preset.label}</span>
              <span className="block text-xs leading-snug text-ink-2">{preset.hint}</span>
            </button>
          ))}
        </div>
        <p className="px-3 pb-1 pt-2 text-xs text-ink-3">
          Thay bố cục cho {SHAPE_LABELS[shape]}. Đang có {layout.length} tiện ích.
        </p>
      </Popover>
    </motion.div>
  );
}

/** Where the pointer is on the grid, in cells. */
function cellAt(grid: HTMLElement, size: Grid, x: number, y: number) {
  const rect = grid.getBoundingClientRect();
  const pitchX = (rect.width + GAP) / size.cols;
  const pitchY = (rect.height + GAP) / size.rows;
  return {
    col: Math.min(size.cols - 1, Math.max(0, Math.floor((x - rect.left + GAP / 2) / pitchX))),
    row: Math.min(size.rows - 1, Math.max(0, Math.floor((y - rect.top + GAP / 2) / pitchY))),
  };
}

/**
 * Relax mode: a screen of widgets on a fixed grid over a moving backdrop. The
 * grid depends on the screen's shape, and so does the layout, so each device
 * keeps its own arrangement.
 */
export default function RelaxMode() {
  const shape = useShape();
  const size = GRIDS[shape];
  const stored = useRelaxLayout((state) => state.layouts[shape]);
  const layout = useMemo(() => stored ?? layoutFor({ layouts: {} }, shape), [stored, shape]);
  const setLayout = useRelaxLayout((state) => state.setLayout);
  const applyPreset = useRelaxLayout((state) => state.applyPreset);
  const setOption = useRelaxLayout((state) => state.setOption);
  const backdrop = useRelaxLayout((state) => state.backdrop);
  const leave = useRelax((state) => state.leave);
  const expanded = usePlayer((state) => state.expanded);
  const [editing, setEditing] = useState(false);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [ghost, setGhost] = useState<(Cells & { ok: boolean }) | null>(null);
  const [offset, setOffset] = useState<{ x: number; y: number } | null>(null);
  const [message, setMessage] = useState('');
  const grid = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);
  const idle = useIdle(!editing);

  // Focus starts inside, so keys and screen readers are with the widgets.
  useLayoutEffect(() => {
    root.current?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      if (document.querySelector('dialog[open]') || usePlayer.getState().expanded) return;
      if (editing) setEditing(false);
      else leave();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [editing, leave]);

  const commit = (next: Placement[] | null, said: string) => {
    if (!next) {
      setMessage('Không có chỗ trống ở đó.');
      return false;
    }
    setLayout(shape, next);
    setMessage(said);
    return true;
  };

  const target = useCallback(
    (state: Drag, x: number, y: number): Cells | null => {
      const item = layout.find((entry) => entry.id === state.id);
      const element = grid.current;
      if (!item || !element) return null;
      const { col, row } = cellAt(element, size, x, y);
      if (state.mode === 'move') {
        return {
          x: Math.min(size.cols - item.w, Math.max(0, col - state.grabX)),
          y: Math.min(size.rows - item.h, Math.max(0, row - state.grabY)),
          w: item.w,
          h: item.h,
        };
      }
      const { min } = WIDGETS[item.kind];
      return {
        x: item.x,
        y: item.y,
        w: Math.min(size.cols - item.x, Math.max(min.w, col - item.x + 1)),
        h: Math.min(size.rows - item.y, Math.max(min.h, row - item.y + 1)),
      };
    },
    [layout, size],
  );

  useEffect(() => {
    if (!drag) return;
    const onMove = (event: globalThis.PointerEvent) => {
      if (event.pointerId !== drag.pointer) return;
      const cells = target(drag, event.clientX, event.clientY);
      if (cells) setGhost({ ...cells, ok: fits(layout, cells, size, drag.id) });
      if (drag.mode === 'move') {
        setOffset({ x: event.clientX - drag.startX, y: event.clientY - drag.startY });
      }
    };
    const onUp = (event: globalThis.PointerEvent) => {
      if (event.pointerId !== drag.pointer) return;
      const cells = target(drag, event.clientX, event.clientY);
      if (cells && fits(layout, cells, size, drag.id)) {
        setLayout(shape, change(layout, drag.id, cells, size) ?? layout);
      }
      setDrag(null);
      setGhost(null);
      setOffset(null);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
    return () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
  }, [drag, layout, setLayout, shape, size, target]);

  const begin = (event: PointerEvent<HTMLElement>, placement: Placement, mode: Drag['mode']) => {
    if (event.button !== 0 || !grid.current) return;
    event.preventDefault();
    event.stopPropagation();
    const { col, row } = cellAt(grid.current, size, event.clientX, event.clientY);
    setDrag({
      id: placement.id,
      mode,
      pointer: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      grabX: col - placement.x,
      grabY: row - placement.y,
    });
    setGhost({ ...placement, ok: true });
  };

  const onKey = (event: KeyboardEvent<HTMLElement>, placement: Placement) => {
    const label = WIDGETS[placement.kind].label;
    if (event.key === 'Delete' || event.key === 'Backspace') {
      event.preventDefault();
      commit(
        layout.filter((item) => item.id !== placement.id),
        `Đã gỡ ${label}.`,
      );
      return;
    }
    const steps: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    const step = steps[event.key];
    if (!step) return;
    event.preventDefault();
    event.stopPropagation();
    const [dx, dy] = step;
    const to = event.shiftKey
      ? { w: placement.w + dx, h: placement.h + dy }
      : { x: placement.x + dx, y: placement.y + dy };
    const next = change(layout, placement.id, to, size);
    const moved = next?.find((item) => item.id === placement.id);
    commit(
      next,
      moved
        ? `${label}: cột ${moved.x + 1}, hàng ${moved.y + 1}, rộng ${moved.w}, cao ${moved.h}.`
        : '',
    );
  };

  const add = (kind: WidgetKind) => {
    const id = `${kind}-${Date.now().toString(36)}`;
    const next = addWidget(layout, kind, shape, id);
    if (!next) {
      setMessage(`Hết chỗ cho ${WIDGETS[kind].label}. Thu nhỏ hoặc gỡ bớt một tiện ích.`);
      return;
    }
    commit(next, `Đã thêm ${WIDGETS[kind].label}.`);
  };

  return (
    <div
      ref={root}
      tabIndex={-1}
      role="region"
      aria-label="Chế độ thư giãn"
      data-behind-sheet
      className="relax fixed inset-0 z-40 outline-none"
      data-editing={editing ? '' : undefined}
    >
      {backdrop === 'player' && (
        <div aria-hidden="true" className="absolute inset-0 bg-canvas">
          <PlayerBackdrop />
        </div>
      )}
      <Toolbar
        editing={editing}
        setEditing={setEditing}
        shape={shape}
        layout={layout}
        onAdd={add}
        onPreset={(preset) => {
          applyPreset(shape, preset);
          setMessage('Đã đổi bố cục.');
        }}
        hidden={idle && !expanded}
      />
      <div
        className={`absolute inset-0 px-[max(1rem,env(safe-area-inset-left))] pb-[max(1rem,env(safe-area-inset-bottom))] pt-[calc(max(0.75rem,env(safe-area-inset-top))+3.5rem)] md:px-6 md:pb-6`}
      >
        <div
          ref={grid}
          className="relax-grid relative grid size-full"
          style={{
            gap: GAP,
            gridTemplateColumns: `repeat(${size.cols}, minmax(0, 1fr))`,
            gridTemplateRows: `repeat(${size.rows}, minmax(0, 1fr))`,
          }}
        >
          {editing &&
            Array.from({ length: size.cols * size.rows }, (_, index) => (
              <span
                key={index}
                aria-hidden="true"
                className="relax-cell"
                style={area({ x: index % size.cols, y: Math.floor(index / size.cols), w: 1, h: 1 })}
              />
            ))}
          {ghost && drag && (
            <span
              aria-hidden="true"
              className="relax-ghost"
              data-ok={ghost.ok}
              style={area(ghost)}
            />
          )}
          {layout.map((placement) => (
            <Frame
              key={placement.id}
              placement={placement}
              editing={editing}
              offset={drag?.id === placement.id && drag.mode === 'move' ? offset : null}
              onPointerDown={begin}
              onKey={onKey}
              onRemove={(item) =>
                commit(
                  layout.filter((entry) => entry.id !== item.id),
                  `Đã gỡ ${WIDGETS[item.kind].label}.`,
                )
              }
              onOption={(item, key, value) => setOption(shape, item.id, key, value)}
            />
          ))}
        </div>
      </div>
      {editing && layout.length === 0 && (
        <p className="pointer-events-none fixed inset-x-0 top-1/2 text-center text-ink-2">
          Chưa có tiện ích nào. Chọn “Thêm tiện ích” hoặc một bố cục mẫu.
        </p>
      )}
      <p id="relax-edit-help" className="sr-only">
        Mũi tên để di chuyển, Shift và mũi tên để đổi cỡ, Delete để gỡ.
      </p>
      <p aria-live="polite" className="sr-only">
        {message}
      </p>
    </div>
  );
}
