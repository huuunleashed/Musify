import { FileUp, Link2, ListPlus, X } from 'lucide-react';
import { useEffect, useId, useRef, useState, type ChangeEvent, type SubmitEvent } from 'react';
import { Link } from 'react-router';
import { Artwork } from '@/design/Artwork';
import { Segmented } from '@/design/Segmented';
import { Glass } from '@/glass';
import { ApiError, fetchSearch, resolveImport, type Track } from '@/lib/api';
import {
  findAll,
  parseCsvList,
  parseTextList,
  readyTrack,
  type Progress,
  type Wanted,
} from '@/library/importing';
import { useLibrary } from '@/library/store';

/** A list read and ready to import: some tracks play as they are, others must be found. */
interface Pending {
  name: string;
  cover: string | null;
  ready: Track[];
  wanted: Wanted[];
  note: string | null;
  convertUrl: string | null;
  /** Where it came from, in a few words. */
  origin: string;
}

type Phase =
  | { kind: 'input' }
  | { kind: 'reading' }
  | { kind: 'preview'; list: Pending }
  | { kind: 'importing'; list: Pending; progress: Progress }
  | {
      kind: 'done';
      playlistId: string;
      name: string;
      added: number;
      total: number;
      missing: Wanted[];
      stopped: boolean;
    };

const PRIMARY =
  'inline-flex items-center justify-center gap-2 rounded-full bg-ink px-5 py-3 font-semibold text-on-ink disabled:opacity-40';
const SECONDARY =
  'inline-flex items-center justify-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong';
const FIELD = 'w-full min-w-0 rounded-2xl bg-wash px-5 py-3 placeholder:text-ink-3';

const TEXT_EXAMPLE = '1. Lạc Trôi - Sơn Tùng M-TP\nĐi Về Nhà | Đen, JustaTee\nPayphone by Maroon 5';

const describe = (wanted: Wanted) =>
  wanted.artist ? `${wanted.title} — ${wanted.artist}` : wanted.title;

/**
 * Brings a playlist in from elsewhere: a YouTube, YouTube Music or Spotify
 * link, a pasted list of songs, or a CSV export. Songs without a YouTube id
 * are found by search, a few at a time, and only kept when they match.
 */
export function ImportPlaylist({ onClose }: { onClose: () => void }) {
  const createPlaylist = useLibrary((state) => state.createPlaylist);
  const addAllToPlaylist = useLibrary((state) => state.addAllToPlaylist);
  const [source, setSource] = useState<'link' | 'text'>('link');
  const [link, setLink] = useState('');
  const [text, setText] = useState('');
  const [phase, setPhase] = useState<Phase>({ kind: 'input' });
  const [error, setError] = useState<string | null>(null);
  const [name, setName] = useState('');
  const work = useRef<AbortController | null>(null);
  const textId = useId();

  // Leaving the page stops any search in progress.
  useEffect(() => () => work.current?.abort(), []);

  const preview = (list: Pending) => {
    setName(list.name);
    setError(null);
    setPhase({ kind: 'preview', list });
  };

  const readLink = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!link.trim()) return;
    work.current?.abort();
    const controller = new AbortController();
    work.current = controller;
    setError(null);
    setPhase({ kind: 'reading' });
    try {
      const read = await resolveImport(link.trim(), controller.signal);
      const ready = read.tracks.map(readyTrack).filter((track): track is Track => track !== null);
      const wanted = read.tracks
        .filter((track) => !track.ready || !track.id)
        .map((track) => ({ title: track.title, artist: track.artist, duration: track.duration }));
      preview({
        name: read.name,
        cover: read.cover,
        ready,
        wanted,
        note: read.note,
        convertUrl: read.convertUrl,
        origin: read.source === 'spotify' ? 'Spotify' : 'YouTube',
      });
    } catch (failure) {
      if (controller.signal.aborted) return;
      setError(failure instanceof ApiError ? failure.message : 'Không đọc được đường link này.');
      setPhase({ kind: 'input' });
    }
  };

  const readText = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    const wanted = parseTextList(text);
    if (wanted.length === 0) {
      setError('Danh sách trống. Mỗi dòng một bài, ví dụ “Lạc Trôi - Sơn Tùng M-TP”.');
      return;
    }
    preview({
      name: 'Danh sách đã nhập',
      cover: null,
      ready: [],
      wanted,
      note: null,
      convertUrl: null,
      origin: 'danh sách',
    });
  };

  const readFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file) return;
    try {
      const wanted = parseCsvList(await file.text());
      if (wanted.length === 0) throw new Error('Tệp CSV không có bài hát nào.');
      preview({
        name: file.name.replace(/\.[^.]+$/, '') || 'Danh sách đã nhập',
        cover: null,
        ready: [],
        wanted,
        note: null,
        convertUrl: null,
        origin: 'tệp CSV',
      });
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : 'Không đọc được tệp này.');
    }
  };

  const start = async (list: Pending) => {
    const playlistId = createPlaylist(name || list.name);
    if (!playlistId) {
      setError('Hãy đặt tên cho playlist.');
      return;
    }
    const finalName =
      useLibrary.getState().playlists.find((item) => item.id === playlistId)?.name ?? name;
    const total = list.ready.length + list.wanted.length;
    if (list.ready.length > 0) addAllToPlaylist(playlistId, list.ready);
    if (list.wanted.length === 0) {
      setPhase({
        kind: 'done',
        playlistId,
        name: finalName,
        added: list.ready.length,
        total,
        missing: [],
        stopped: false,
      });
      return;
    }

    const controller = new AbortController();
    work.current = controller;
    setPhase({
      kind: 'importing',
      list,
      progress: { done: 0, total: list.wanted.length, found: 0 },
    });
    const found = await findAll(
      list.wanted,
      (query, signal) => fetchSearch(query, 0, signal).then((page) => page.results),
      {
        signal: controller.signal,
        onProgress: (progress) => setPhase({ kind: 'importing', list, progress }),
      },
    );
    addAllToPlaylist(playlistId, found.tracks);
    setPhase({
      kind: 'done',
      playlistId,
      name: finalName,
      added: list.ready.length + found.tracks.length,
      total,
      missing: found.missing,
      stopped: controller.signal.aborted,
    });
  };

  const reset = () => {
    work.current?.abort();
    setError(null);
    setPhase({ kind: 'input' });
  };

  return (
    <Glass
      as="section"
      variant="panel"
      aria-label="Nhập playlist"
      className="mt-6 rounded-panel p-5 sm:p-6"
    >
      <div className="flex items-start justify-between gap-4">
        <div>
          <h2 className="font-display text-xl font-bold">Nhập playlist</h2>
          <p className="mt-1 text-sm text-ink-2">
            Từ YouTube, YouTube Music hoặc Spotify; hoặc dán danh sách bài, hoặc chọn tệp CSV.
          </p>
        </div>
        <button
          type="button"
          onClick={() => {
            work.current?.abort();
            onClose();
          }}
          aria-label="Đóng"
          className="grid size-10 shrink-0 place-items-center rounded-full text-ink-2 hover:bg-wash-strong hover:text-ink"
        >
          <X aria-hidden="true" className="size-5" />
        </button>
      </div>

      {(phase.kind === 'input' || phase.kind === 'reading') && (
        <div className="mt-5 space-y-4">
          <div className="sm:w-80">
            <Segmented
              label="Nguồn"
              value={source}
              options={[
                { value: 'link', label: 'Đường link' },
                { value: 'text', label: 'Danh sách bài' },
              ]}
              onChange={(value) => {
                setSource(value);
                setError(null);
              }}
            />
          </div>

          {source === 'link' ? (
            <form
              onSubmit={(event) => void readLink(event)}
              className="flex flex-col gap-2 sm:flex-row"
            >
              <label className="sr-only" htmlFor={`${textId}-link`}>
                Đường link playlist, album hoặc bài hát
              </label>
              <input
                id={`${textId}-link`}
                value={link}
                onChange={(event) => setLink(event.target.value)}
                placeholder="https://open.spotify.com/playlist/… hoặc youtube.com/playlist?list=…"
                inputMode="url"
                autoComplete="off"
                maxLength={2048}
                className={`${FIELD} sm:flex-1 sm:rounded-full`}
              />
              <button
                type="submit"
                disabled={!link.trim() || phase.kind === 'reading'}
                className={PRIMARY}
              >
                <Link2 aria-hidden="true" className="size-4" />
                {phase.kind === 'reading' ? 'Đang đọc…' : 'Đọc link'}
              </button>
            </form>
          ) : (
            <form onSubmit={readText} className="space-y-2">
              <label className="text-xs text-ink-2" htmlFor={`${textId}-text`}>
                Mỗi dòng một bài
              </label>
              <textarea
                id={`${textId}-text`}
                value={text}
                onChange={(event) => setText(event.target.value)}
                rows={6}
                placeholder={TEXT_EXAMPLE}
                className={`${FIELD} block resize-y font-mono text-sm`}
              />
              <div className="flex flex-wrap gap-2">
                <button type="submit" disabled={!text.trim()} className={PRIMARY}>
                  <ListPlus aria-hidden="true" className="size-4" />
                  Đọc danh sách
                </button>
                <label className={`${SECONDARY} cursor-pointer focus-within:outline-2`}>
                  <FileUp aria-hidden="true" className="size-4" />
                  Chọn tệp CSV
                  <input
                    type="file"
                    accept=".csv,text/csv"
                    onChange={(event) => void readFile(event)}
                    className="sr-only"
                  />
                </label>
              </div>
            </form>
          )}
        </div>
      )}

      {phase.kind === 'preview' && (
        <div className="mt-5">
          <div className="flex items-center gap-4">
            <Artwork url={phase.list.cover} className="size-20 shrink-0 rounded-art sm:size-24" />
            <div className="min-w-0 flex-1">
              <label className="text-xs text-ink-2" htmlFor={`${textId}-name`}>
                Tên playlist
              </label>
              <input
                id={`${textId}-name`}
                value={name}
                onChange={(event) => setName(event.target.value)}
                maxLength={80}
                className={`${FIELD} mt-1 rounded-full`}
              />
              <p className="mt-2 text-sm text-ink-2">
                {phase.list.ready.length + phase.list.wanted.length} bài từ {phase.list.origin}
                {phase.list.wanted.length > 0 &&
                  (phase.list.ready.length > 0
                    ? ` · ${phase.list.wanted.length} bài sẽ được tìm trên YouTube`
                    : ' · sẽ được tìm trên YouTube')}
              </p>
            </div>
          </div>
          {phase.list.note && (
            <p className="mt-4 rounded-2xl bg-wash px-4 py-3 text-sm">
              {phase.list.note}
              {phase.list.convertUrl && (
                <>
                  {' '}
                  <a
                    href={phase.list.convertUrl}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="font-medium underline underline-offset-2"
                  >
                    Chuyển playlist sang YouTube
                  </a>
                </>
              )}
            </p>
          )}
          <ol className="mt-4 grid gap-x-6 gap-y-1 text-sm text-ink-2 sm:grid-cols-2 xl:grid-cols-3">
            {[
              ...phase.list.ready.map((track) => `${track.title} — ${track.artist}`),
              ...phase.list.wanted.map(describe),
            ]
              .slice(0, 9)
              .map((line, index) => (
                <li key={index} className="truncate">
                  {line}
                </li>
              ))}
          </ol>
          <div className="mt-5 flex flex-wrap gap-2">
            <button
              type="button"
              disabled={!name.trim()}
              onClick={() => void start(phase.list)}
              className={PRIMARY}
            >
              Nhập vào playlist mới
            </button>
            <button type="button" onClick={reset} className={SECONDARY}>
              Chọn nguồn khác
            </button>
          </div>
        </div>
      )}

      {phase.kind === 'importing' && (
        <div className="mt-5" aria-live="polite">
          <p className="font-medium">
            Đang tìm trên YouTube: {phase.progress.done}/{phase.progress.total} bài
            <span className="text-ink-2"> · đã thấy {phase.progress.found}</span>
          </p>
          <div
            role="progressbar"
            aria-label="Tiến độ nhập playlist"
            aria-valuemin={0}
            aria-valuemax={phase.progress.total}
            aria-valuenow={phase.progress.done}
            className="mt-3 h-1.5 overflow-hidden rounded-full bg-wash"
          >
            <div
              className="h-full origin-left rounded-full bg-accent transition-transform duration-200 ease-linear"
              style={{
                transform: `scaleX(${phase.progress.total ? phase.progress.done / phase.progress.total : 0})`,
              }}
            />
          </div>
          <button
            type="button"
            onClick={() => work.current?.abort()}
            className={`${SECONDARY} mt-4`}
          >
            Dừng và giữ các bài đã tìm thấy
          </button>
        </div>
      )}

      {phase.kind === 'done' && (
        <div className="mt-5" aria-live="polite">
          <p className="font-medium">
            {phase.stopped ? 'Đã dừng. ' : ''}Đã thêm {phase.added}/{phase.total} bài vào “
            {phase.name}”.
          </p>
          {phase.missing.length > 0 && (
            <details className="mt-3 text-sm">
              <summary className="cursor-pointer text-ink-2">
                Không tìm thấy {phase.missing.length} bài
              </summary>
              <ul className="mt-2 grid gap-x-6 gap-y-1 text-ink-2 sm:grid-cols-2 xl:grid-cols-3">
                {phase.missing.map((wanted, index) => (
                  <li key={index} className="truncate">
                    {describe(wanted)}
                  </li>
                ))}
              </ul>
            </details>
          )}
          <div className="mt-5 flex flex-wrap gap-2">
            <Link to={`/library/playlist/${phase.playlistId}`} className={PRIMARY}>
              Mở playlist
            </Link>
            <button type="button" onClick={reset} className={SECONDARY}>
              Nhập danh sách khác
            </button>
          </div>
        </div>
      )}

      {error && (
        <p role="alert" className="mt-4 text-sm text-danger">
          {error}
        </p>
      )}
    </Glass>
  );
}
