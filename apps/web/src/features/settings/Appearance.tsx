import { Check, ImagePlus, LoaderCircle, RefreshCw, Sofa, Trash2 } from 'lucide-react';
import {
  useEffect,
  useMemo,
  useRef,
  type ChangeEvent,
  type MouseEvent,
  type ReactNode,
} from 'react';
import { artworkSource } from '@/design/Artwork';
import { useMotion, useReducedMotion } from '@/design/motion';
import { useRelax } from '@/design/relax';
import { Range } from '@/design/Range';
import { Segmented } from '@/design/Segmented';
import { originOf, revealChange, type Point } from '@/design/reveal';
import {
  ACCENTS,
  SCHEMES,
  toneOf,
  useTheme,
  type Accent,
  type Scheme,
  type ThemeMode,
} from '@/design/theme';
import { toast } from '@/design/toast';
import {
  CUSTOM_WALLPAPER,
  MAX_BLUR,
  MAX_DIM,
  NO_WALLPAPER,
  suggestedDim,
  type ImageLight,
  type WallpaperId,
} from '@/design/wallpaper';
import { WALLPAPER_PRESETS, wallpaperPreset } from '@/design/wallpapers';
import { useWallpaper, useWallpaperDim, type CustomPicture } from '@/design/wallpaperStore';
import { useLibrary } from '@/library/store';
import { PlayerBackdropControls } from '@/player/BackdropControls';
import { LyricFontPicker } from '@/player/LyricFontControls';
import { usePlayer } from '@/player/store';
import { LOOKS, activeLook, type Look } from './looks';
import { MiniApp, type MiniPicture } from './MiniApp';

/** A swatch for each accent. Graphite is grey; following the artwork is every colour. */
function swatch(accent: (typeof ACCENTS)[number]): string {
  if (accent.hue === null) {
    return 'conic-gradient(from 210deg, hsl(165 70% 55%), hsl(215 75% 60%), hsl(285 65% 62%), hsl(340 75% 60%), hsl(165 70% 55%))';
  }
  if (accent.id === 'graphite') return 'hsl(240 4% 58%)';
  return `hsl(${accent.hue} 78% 58%)`;
}

const SYSTEM_CHOICE = { id: 'system', label: 'Hệ thống', hint: 'Sáng hay tối theo máy' } as const;

/** The parts of a preview that come from what the listener has been playing. */
function usePreviewArt(): string[] {
  const history = useLibrary((state) => state.history);
  const playing = usePlayer((state) => state.current?.thumbnail ?? null);
  return useMemo(() => {
    const urls = [playing, ...history.map((entry) => entry.track.thumbnail)].filter(
      (url): url is string => Boolean(url),
    );
    return [...new Set(urls)].slice(0, 5).map((url) => artworkSource(url, 'sm').src);
  }, [history, playing]);
}

function pictureFor(
  id: WallpaperId,
  custom: CustomPicture | null,
): (MiniPicture & { light: ImageLight }) | null {
  if (id === CUSTOM_WALLPAPER) {
    return custom ? { src: custom.url, focus: '50% 50%', light: custom.light } : null;
  }
  const preset = wallpaperPreset(id);
  return preset ? { src: preset.thumb, focus: preset.focus, light: preset.light } : null;
}

/** Waits until a picture can be drawn, so a reveal does not open onto an empty backdrop. */
function preload(id: WallpaperId): Promise<void> {
  const preset = wallpaperPreset(id);
  if (!preset) return Promise.resolve();
  const image = new Image();
  image.src = preset.src;
  return image.decode().catch(() => undefined);
}

// --- Building blocks --------------------------------------------------------------

function Group({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="min-w-0">
      <h3 className="text-sm font-semibold">{title}</h3>
      {hint && <p className="mt-0.5 text-xs text-ink-3">{hint}</p>}
      <div className="mt-3">{children}</div>
    </div>
  );
}

/**
 * A row of preview cards. One line, never wrapped: where the cards fit they
 * share the width, and where they do not (a phone, a narrow window) the row
 * scrolls sideways to the window edge, so no card is left alone on a second line.
 */
function ChoiceRow({ label, children }: { label: string; children: ReactNode }) {
  const row = useRef<HTMLDivElement>(null);
  // On arrival, bring the current choice into view if the row scrolls. Only then:
  // later choices are made by tapping cards that are already in view.
  useEffect(() => {
    const element = row.current;
    const chosen = element?.querySelector<HTMLElement>('[aria-pressed="true"]');
    if (!element || !chosen) return;
    const start = chosen.offsetLeft;
    const end = start + chosen.offsetWidth;
    if (start >= element.scrollLeft && end <= element.scrollLeft + element.clientWidth) return;
    element.scrollTo({ left: start - (element.clientWidth - chosen.offsetWidth) / 2 });
  }, []);
  return (
    <div
      ref={row}
      role="group"
      aria-label={label}
      className="bleed relative grid snap-x snap-mandatory auto-cols-[minmax(9.5rem,1fr)] grid-flow-col gap-x-3 -mt-2 overflow-x-auto pb-3 pt-2 [scrollbar-color:var(--wash-strong)_transparent] [scrollbar-width:thin] sm:gap-x-4"
    >
      {children}
    </div>
  );
}

const CARD = 'min-w-0 snap-start';

function Choice({
  selected,
  label,
  hint,
  onSelect,
  preview,
  footer,
}: {
  selected: boolean;
  label: string;
  hint: string;
  onSelect: (event: MouseEvent<HTMLButtonElement>) => void;
  preview: ReactNode;
  footer?: ReactNode;
}) {
  return (
    <div className={CARD}>
      <button
        type="button"
        aria-pressed={selected}
        onClick={onSelect}
        className="choice group block w-full rounded-[1.1rem] text-left"
      >
        <span
          className={`relative block rounded-[1.1rem] p-[3px] transition-shadow duration-200 ${
            selected
              ? 'ring-2 ring-ink ring-inset'
              : 'ring-1 ring-line ring-inset group-hover:ring-ink-3'
          }`}
        >
          <span className="block overflow-hidden rounded-[0.85rem]">{preview}</span>
          {selected && (
            <span className="choice-check absolute right-2.5 top-2.5 grid size-6 place-items-center rounded-full bg-ink text-on-ink shadow-md">
              <Check aria-hidden="true" className="size-3.5" strokeWidth={3} />
            </span>
          )}
        </span>
        <span className="mt-2 block truncate text-sm font-semibold">{label}</span>
        <span className="block truncate text-xs text-ink-3">{hint}</span>
      </button>
      {footer}
    </div>
  );
}

// --- Sections ---------------------------------------------------------------------

interface Preview {
  scheme: Scheme;
  accent: Accent;
  art: string[];
  wallpaper: WallpaperId;
  custom: CustomPicture | null;
  dim: number;
}

function Looks({ current }: { current: Preview & { mode: ThemeMode } }) {
  const active = activeLook(LOOKS, {
    mode: current.mode,
    accent: current.accent,
    wallpaper: current.wallpaper,
  });
  const apply = (look: Look, at: Point) => {
    void preload(look.wallpaper).then(() =>
      revealChange(() => {
        // Scheme first: the wallpaper's starting dim depends on it.
        useTheme.getState().update({ mode: look.scheme, accent: look.accent });
        useWallpaper.getState().choose(look.wallpaper);
      }, at),
    );
  };
  return (
    <Group title="Bộ giao diện" hint="Một chạm đổi cả màu nền, màu nhấn và ảnh nền.">
      <ChoiceRow label="Bộ giao diện">
        {LOOKS.map((look) => {
          const picture = pictureFor(look.wallpaper, current.custom);
          return (
            <Choice
              key={look.id}
              selected={active?.id === look.id}
              label={look.label}
              hint={look.hint}
              onSelect={(event) => apply(look, originOf(event))}
              preview={
                <MiniApp
                  scheme={look.scheme}
                  accent={look.accent}
                  picture={picture}
                  dim={picture ? suggestedDim(picture.light, toneOf(look.scheme)) : 0}
                  art={current.art}
                />
              }
            />
          );
        })}
      </ChoiceRow>
    </Group>
  );
}

function Schemes({ current }: { current: Preview & { mode: ThemeMode } }) {
  const update = useTheme((state) => state.update);
  const picture = pictureFor(current.wallpaper, current.custom);
  const choose = (mode: ThemeMode, event: MouseEvent<HTMLButtonElement>) => {
    if (mode === current.mode) return;
    revealChange(() => update({ mode }), originOf(event));
  };
  const mini = (scheme: Scheme, className?: string) => (
    <MiniApp
      scheme={scheme}
      accent={current.accent}
      picture={picture}
      dim={current.dim}
      art={current.art}
      className={className}
    />
  );
  return (
    <Group title="Chế độ màu">
      <ChoiceRow label="Chế độ màu">
        <Choice
          selected={current.mode === 'system'}
          label={SYSTEM_CHOICE.label}
          hint={SYSTEM_CHOICE.hint}
          onSelect={(event) => choose('system', event)}
          preview={
            <span className="relative block">
              {mini('dark')}
              {mini(
                'light',
                'absolute inset-0 [clip-path:polygon(60%_0,100%_0,100%_100%,40%_100%)]',
              )}
            </span>
          }
        />
        {SCHEMES.map((scheme) => (
          <Choice
            key={scheme.id}
            selected={current.mode === scheme.id}
            label={scheme.label}
            hint={scheme.hint}
            onSelect={(event) => choose(scheme.id, event)}
            preview={mini(scheme.id)}
          />
        ))}
      </ChoiceRow>
    </Group>
  );
}

function Accents({ accent }: { accent: Accent }) {
  const update = useTheme((state) => state.update);
  return (
    <Group
      title="Màu nhấn"
      hint="Tô nút phát, thanh tiến trình, bài đang nghe và ánh sáng sau trang."
    >
      <div role="group" aria-label="Màu nhấn" className="flex flex-wrap gap-2">
        {ACCENTS.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => update({ accent: item.id })}
            aria-pressed={accent === item.id}
            className={`flex items-center gap-2 rounded-full py-1.5 pl-1.5 pr-3.5 text-sm font-medium transition-colors ${
              accent === item.id
                ? 'bg-ink text-on-ink'
                : 'bg-wash text-ink-2 hover:bg-wash-strong hover:text-ink'
            }`}
          >
            <span
              aria-hidden="true"
              className="size-6 rounded-full"
              style={{ background: swatch(item) }}
            />
            {item.label}
          </button>
        ))}
      </div>
    </Group>
  );
}

const SMALL_ACTION =
  'inline-flex min-h-9 items-center gap-1.5 rounded-full px-2.5 text-xs font-medium text-ink-2 transition-colors hover:bg-wash hover:text-ink';

function Wallpapers({ current }: { current: Preview }) {
  const choose = useWallpaper((state) => state.choose);
  const tune = useWallpaper((state) => state.tune);
  const addCustom = useWallpaper((state) => state.addCustom);
  const removeCustom = useWallpaper((state) => state.removeCustom);
  const preparing = useWallpaper((state) => state.preparing);
  const blur = useWallpaper((state) => state.blur);
  const ownDim = useWallpaper((state) => state.dim);
  const aurora = useTheme((state) => state.aurora);
  const update = useTheme((state) => state.update);
  const file = useRef<HTMLInputElement>(null);
  const tone = toneOf(current.scheme);

  const pick = (id: WallpaperId, event: MouseEvent<HTMLButtonElement>) => {
    if (id === current.wallpaper) return;
    const at = originOf(event);
    void preload(id).then(() => revealChange(() => choose(id), at));
  };

  const upload = async (event: ChangeEvent<HTMLInputElement>) => {
    const [chosen] = event.target.files ?? [];
    event.target.value = ''; // let the same file be chosen again
    if (!chosen) return;
    const problem = await addCustom(chosen);
    toast(problem ?? 'Đã đặt ảnh của bạn làm ảnh nền');
  };

  const mini = (id: WallpaperId) => {
    const picture = pictureFor(id, current.custom);
    const dim =
      id === current.wallpaper ? current.dim : picture ? suggestedDim(picture.light, tone) : 0;
    return (
      <MiniApp
        scheme={current.scheme}
        accent={current.accent}
        picture={picture}
        dim={dim}
        art={current.art}
      />
    );
  };

  const custom = current.custom;
  const hasPicture = current.wallpaper !== NO_WALLPAPER;

  return (
    <Group
      title="Ảnh nền"
      hint="Thay ánh sáng cực quang bằng một bức ảnh. Ảnh của bạn chỉ lưu trên máy này."
    >
      <ChoiceRow label="Ảnh nền">
        <Choice
          selected={current.wallpaper === NO_WALLPAPER}
          label="Cực quang"
          hint="Ánh sáng theo màu nhấn"
          onSelect={(event) => pick(NO_WALLPAPER, event)}
          preview={mini(NO_WALLPAPER)}
        />
        {WALLPAPER_PRESETS.map((preset) => (
          <Choice
            key={preset.id}
            selected={current.wallpaper === preset.id}
            label={preset.label}
            hint={preset.hint}
            onSelect={(event) => pick(preset.id, event)}
            preview={mini(preset.id)}
          />
        ))}
        {custom ? (
          <Choice
            selected={current.wallpaper === CUSTOM_WALLPAPER}
            label="Ảnh của bạn"
            hint="Lưu trên máy này"
            onSelect={(event) => pick(CUSTOM_WALLPAPER, event)}
            preview={mini(CUSTOM_WALLPAPER)}
            footer={
              <div className="-ml-2.5 mt-1 flex flex-wrap">
                <button
                  type="button"
                  onClick={() => file.current?.click()}
                  disabled={preparing}
                  className={SMALL_ACTION}
                >
                  {preparing ? (
                    <LoaderCircle aria-hidden="true" className="size-3.5 animate-spin" />
                  ) : (
                    <RefreshCw aria-hidden="true" className="size-3.5" />
                  )}
                  Đổi ảnh
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void removeCustom().then(() => toast('Đã xóa ảnh của bạn khỏi máy này'))
                  }
                  className={SMALL_ACTION}
                >
                  <Trash2 aria-hidden="true" className="size-3.5" />
                  Xóa ảnh
                </button>
              </div>
            }
          />
        ) : (
          <div className={CARD}>
            <button
              type="button"
              onClick={() => file.current?.click()}
              disabled={preparing}
              className="choice group block w-full rounded-[1.1rem] text-left"
            >
              <span className="block rounded-[1.1rem] p-[3px] ring-1 ring-line ring-inset transition-shadow group-hover:ring-ink-3">
                <span className="grid aspect-[16/10] place-items-center rounded-[0.85rem] border border-dashed border-ink-3 bg-wash text-ink-2 transition-colors group-hover:bg-wash-strong group-hover:text-ink">
                  {preparing ? (
                    <LoaderCircle aria-hidden="true" className="size-6 animate-spin" />
                  ) : (
                    <ImagePlus aria-hidden="true" className="size-6" />
                  )}
                </span>
              </span>
              <span className="mt-2 block truncate text-sm font-semibold">
                {preparing ? 'Đang xử lý ảnh…' : 'Ảnh của bạn'}
              </span>
              <span className="block truncate text-xs text-ink-3">JPG, PNG, WebP, GIF, AVIF</span>
            </button>
          </div>
        )}
      </ChoiceRow>
      <input
        ref={file}
        type="file"
        accept="image/jpeg,image/png,image/webp,image/gif,image/avif"
        onChange={(event) => void upload(event)}
        className="sr-only"
        aria-label="Chọn ảnh làm ảnh nền"
        tabIndex={-1}
      />

      <div className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(min(100%,17rem),1fr))] gap-x-10 gap-y-6">
        {hasPicture ? (
          <>
            <Range
              label="Làm mờ ảnh"
              ends={['Rõ nét', 'Mờ']}
              min={0}
              max={MAX_BLUR}
              step={1}
              value={blur}
              format={(value) => `${value} px`}
              onChange={(value) => tune({ blur: value })}
            />
            <Range
              label="Phủ màu nền lên ảnh"
              ends={['Ảnh rõ', 'Chữ dễ đọc']}
              max={MAX_DIM}
              value={current.dim}
              // Until the listener moves it, the cover follows the picture and the scheme.
              format={(value) =>
                ownDim === null
                  ? `Tự động · ${Math.round(value * 100)}%`
                  : `${Math.round(value * 100)}%`
              }
              onChange={(value) => tune({ dim: value })}
            />
          </>
        ) : (
          <Segmented
            label="Ánh sáng nền"
            value={aurora}
            options={[
              { value: 'full', label: 'Đầy đủ' },
              { value: 'subtle', label: 'Nhẹ, đứng yên' },
              { value: 'off', label: 'Tắt' },
            ]}
            onChange={(value) => update({ aurora: value })}
          />
        )}
      </div>
    </Group>
  );
}

function Relax() {
  const enter = useRelax((state) => state.enter);
  return (
    <Group
      title="Chế độ thư giãn"
      hint="Một màn hình tiện ích trên nền chuyển động: đồng hồ, sóng nhạc, lời bài hát, lịch, ghi chú, hẹn giờ tập trung và nhiều hơn. Tự sắp xếp trên lưới, mỗi kiểu màn hình một bố cục. Phím T để mở, Esc để quay lại."
    >
      <button
        type="button"
        onClick={(event) => enter(originOf(event))}
        className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong"
      >
        <Sofa aria-hidden="true" className="size-4" />
        Mở Chế độ thư giãn
      </button>
    </Group>
  );
}

/** How much the backdrops move, here and in the player, and the app-wide "less motion". */
function Motion() {
  const reduce = useMotion((state) => state.reduce);
  const backdrop = useMotion((state) => state.backdrop);
  const update = useMotion((state) => state.update);
  const reduced = useReducedMotion();
  return (
    <Group
      title="Chuyển động"
      hint="Nền của ứng dụng và của trình phát. Giảm chuyển động giữ mọi thứ đứng yên và tắt các hiệu ứng chuyển cảnh."
    >
      <div className="grid gap-6 lg:grid-cols-2">
        <div className="space-y-4">
          <Segmented
            label="Giảm chuyển động"
            value={reduce}
            options={[
              { value: 'system', label: 'Theo hệ thống' },
              { value: 'on', label: 'Bật' },
              { value: 'off', label: 'Tắt' },
            ]}
            onChange={(value) => update({ reduce: value })}
          />
          <Segmented
            label="Nền ứng dụng"
            value={reduced ? 'still' : backdrop}
            options={[
              { value: 'still', label: 'Tĩnh' },
              { value: 'breathe', label: 'Thở' },
              { value: 'flow', label: 'Trôi' },
            ]}
            onChange={(value) => update({ backdrop: value })}
          />
        </div>
        <PlayerBackdropControls />
      </div>
    </Group>
  );
}

/** Scheme, accent, backdrop and ready-made looks, each shown as the app in miniature. */
export function Appearance() {
  const mode = useTheme((state) => state.mode);
  const scheme = useTheme((state) => state.scheme);
  const accent = useTheme((state) => state.accent);
  const wallpaper = useWallpaper((state) => state.id);
  const custom = useWallpaper((state) => state.custom);
  const dim = useWallpaperDim();
  const art = usePreviewArt();
  const current = { mode, scheme, accent, art, wallpaper, custom, dim };

  return (
    <section className="col-span-full min-w-0">
      <h2 className="font-display text-2xl font-bold">Giao diện</h2>
      <div className="mt-5 space-y-10">
        <Looks current={current} />
        <Schemes current={current} />
        <Accents accent={accent} />
        <Wallpapers current={current} />
        <Motion />
        <Group
          title="Lời bài hát"
          hint="Phông chữ của lời trong trình phát. Ô lời bài hát ở Chế độ thư giãn theo phông này, hoặc chọn phông riêng."
        >
          <div className="max-w-xl">
            <LyricFontPicker />
          </div>
        </Group>
        <Relax />
      </div>
    </section>
  );
}
