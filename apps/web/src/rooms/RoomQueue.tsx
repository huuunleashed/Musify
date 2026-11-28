import { SkipForward, X } from 'lucide-react';
import { Artwork } from '@/design/Artwork';
import { formatDuration } from '@/lib/format';
import { usePlayer } from '@/player/store';
import { canControl, type QueuedTrack } from './protocol';
import { useRooms } from './store';

const NONE: QueuedTrack[] = [];

/** The room's shared queue. Shown on the room page and in the full-screen player. */
export function RoomQueue() {
  const queue = useRooms((state) => state.live?.queue ?? NONE);
  const userId = useRooms((state) => state.userId);
  const isHost = useRooms((state) => state.live?.room.hostUserId === state.userId);
  const leads = useRooms(
    (state) => state.live !== null && canControl(state.live.room, state.userId),
  );
  const removeFromQueue = useRooms((state) => state.removeFromQueue);
  const next = usePlayer((state) => state.next);

  if (queue.length === 0) {
    return (
      <p className="text-ink-2">
        {leads
          ? 'Hàng chờ chung đang trống. Hết bài này, Musify phát tiếp từ hàng chờ của bạn hoặc những bài tương tự.'
          : 'Hàng chờ chung đang trống. Tìm một bài để gửi cho phòng.'}
      </p>
    );
  }

  return (
    <ol className="track-grid">
      <li className="col-span-full mb-2 flex min-h-9 items-center justify-between gap-3">
        <span className="text-sm text-ink-2">{queue.length} bài đang chờ</span>
        {leads && (
          <button
            type="button"
            onClick={next}
            className="inline-flex items-center gap-2 rounded-full bg-wash px-3.5 py-1.5 text-sm font-medium transition-colors hover:bg-wash-strong"
          >
            <SkipForward aria-hidden="true" className="size-4" fill="currentColor" />
            Phát bài tiếp
          </button>
        )}
      </li>
      {queue.map((track) => (
        <li key={track.id} className="flex items-center gap-1 rounded-xl">
          <div className="grid min-w-0 flex-1 grid-cols-[2.75rem_minmax(0,1fr)_auto] items-center gap-3 px-2 py-1.5">
            <Artwork url={track.thumbnail || null} className="rounded-art" />
            <span className="min-w-0">
              <span className="block truncate text-sm font-medium">{track.title}</span>
              <span className="block truncate text-xs text-ink-2">
                {track.artist}
                {track.addedBy && ` · ${track.addedBy.name} thêm`}
              </span>
              {track.note && (
                <span className="block truncate text-xs text-ink-3">“{track.note}”</span>
              )}
            </span>
            <span className="tabular text-xs text-ink-3">{formatDuration(track.duration)}</span>
          </div>
          {/* The server lets the host remove anything and members remove their own. */}
          {(isHost || track.addedBy?.id === userId) && (
            <button
              type="button"
              onClick={() => removeFromQueue(track.id)}
              aria-label={`Xóa ${track.title} khỏi hàng chờ chung`}
              className="grid size-10 shrink-0 place-items-center rounded-full text-ink-3 hover:bg-wash-strong hover:text-ink"
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          )}
        </li>
      ))}
    </ol>
  );
}
