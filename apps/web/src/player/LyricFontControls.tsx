import { Type } from 'lucide-react';
import { Popover, usePopover } from '@/design/Popover';
import { LYRIC_FONTS, useLyricFont } from './lyricFont';

/** The lyric faces side by side, each written in itself. */
export function LyricFontPicker() {
  const font = useLyricFont((state) => state.font);
  const setFont = useLyricFont((state) => state.setFont);
  return (
    <fieldset>
      <legend className="text-xs text-ink-2">Phông chữ lời bài hát</legend>
      <div className="mt-1.5 grid grid-cols-[repeat(auto-fill,minmax(6.5rem,1fr))] gap-1.5">
        {LYRIC_FONTS.map((face) => (
          <button
            key={face.value}
            type="button"
            aria-pressed={font === face.value}
            onClick={() => setFont(face.value)}
            className="flex min-h-16 flex-col items-start justify-center rounded-2xl bg-wash px-3 py-2 text-left transition-colors hover:bg-wash-strong aria-pressed:bg-ink aria-pressed:text-on-ink"
          >
            <span
              aria-hidden="true"
              className="text-2xl leading-none"
              style={{
                fontFamily: face.family,
                fontWeight: face.weight,
                fontSize: face.sizeAdjust ? `${1.5 * face.sizeAdjust}rem` : undefined,
              }}
            >
              Aa
            </span>
            <span className="mt-1 text-xs font-medium">{face.label}</span>
          </button>
        ))}
      </div>
    </fieldset>
  );
}

/** The player's way to the lyric font, beside the lyrics. */
export function LyricFontButton() {
  const popover = usePopover();
  return (
    <>
      <button
        type="button"
        onClick={popover.toggle}
        aria-haspopup="dialog"
        aria-expanded={popover.open}
        aria-label="Phông chữ lời bài hát"
        className="grid size-10 place-items-center rounded-full text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink aria-expanded:bg-wash-strong"
      >
        <Type aria-hidden="true" className="size-5" />
      </button>
      <Popover
        placement={popover.placement}
        trigger={popover.trigger}
        onClose={popover.close}
        label="Phông chữ lời bài hát"
        role="dialog"
        wide
      >
        <div className="p-3">
          <LyricFontPicker />
        </div>
      </Popover>
    </>
  );
}
