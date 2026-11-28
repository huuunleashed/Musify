import {
  ArrowDownToLine,
  ArrowLeft,
  CircleX,
  Heart,
  HeartOff,
  ListEnd,
  ListPlus,
  ListStart,
  MoreHorizontal,
  Plus,
  Radio,
  Trash2,
  UserRound,
} from 'lucide-react';
import { useState, type ReactNode, type SubmitEvent } from 'react';
import { useNavigate } from 'react-router';
import { MenuItem, Popover, usePopover } from '@/design/Popover';
import { toast } from '@/design/toast';
import { progressLabel } from '@/downloads/model';
import { useDownloads } from '@/downloads/store';
import type { Track } from '@/lib/api';
import { isFavorite, useLibrary } from '@/library/store';
import { usePlayer } from '@/player/store';
import { addsDirectly } from '@/rooms/protocol';
import { useRooms } from '@/rooms/store';

/** The lead artist of a credit line such as "MIN, Trúc Nhân" or "A ft. B". */
export function leadArtist(credit: string): string {
  return (credit.split(/,|&|\bft\.?|\bfeat\.?|\bx\b/i)[0] ?? credit).trim();
}

interface TrackMenuProps {
  track: Track;
  /** Extra entries for the list the row sits in (e.g. "remove from this playlist"). */
  extra?: (close: () => void) => ReactNode;
}

function PlaylistPicker({
  track,
  onBack,
  onDone,
}: {
  track: Track;
  onBack: () => void;
  onDone: () => void;
}) {
  const playlists = useLibrary((state) => state.playlists);
  const addToPlaylist = useLibrary((state) => state.addToPlaylist);
  const createPlaylist = useLibrary((state) => state.createPlaylist);
  const [name, setName] = useState('');

  const create = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (createPlaylist(name, track)) {
      toast(`Đã tạo playlist và thêm “${track.title}”`);
      onDone();
    }
  };

  return (
    <>
      <MenuItem icon={<ArrowLeft className="size-4" />} onSelect={onBack}>
        Quay lại
      </MenuItem>
      <div className="max-h-52 overflow-y-auto">
        {playlists.map((playlist) => (
          <MenuItem
            key={playlist.id}
            icon={<ListPlus className="size-4" />}
            onSelect={() => {
              addToPlaylist(playlist.id, track);
              toast(`Đã thêm vào “${playlist.name}”`);
              onDone();
            }}
          >
            {playlist.name}
          </MenuItem>
        ))}
      </div>
      <form onSubmit={create} className="mt-1 flex gap-2 p-1">
        <input
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder="Playlist mới"
          aria-label="Tên playlist mới"
          maxLength={80}
          className="min-w-0 flex-1 rounded-full bg-wash px-4 py-2 text-sm placeholder:text-ink-3"
        />
        <button
          type="submit"
          disabled={!name.trim()}
          aria-label="Tạo playlist"
          className="grid size-10 shrink-0 place-items-center rounded-full bg-ink text-on-ink disabled:opacity-40"
        >
          <Plus aria-hidden="true" className="size-4" />
        </button>
      </form>
    </>
  );
}

/** Keep this track on the device, stop doing so, or remove the copy. */
function DownloadItem({ track, close }: { track: Track; close: () => void }) {
  const saved = useDownloads((state) => track.id in state.saved);
  const transfer = useDownloads((state) => state.active[track.id]);
  const waiting = useDownloads((state) => state.waiting.some((item) => item.id === track.id));
  const download = useDownloads((state) => state.download);
  const cancel = useDownloads((state) => state.cancel);
  const remove = useDownloads((state) => state.remove);

  if (saved) {
    return (
      <MenuItem
        icon={<Trash2 className="size-4" />}
        onSelect={() => {
          void remove(track.id).then(() => toast('Đã xóa bản tải về'));
          close();
        }}
      >
        Xóa bản đã tải
      </MenuItem>
    );
  }
  if (transfer || waiting) {
    return (
      <MenuItem
        icon={<CircleX className="size-4" />}
        onSelect={() => {
          cancel(track.id);
          toast('Đã hủy tải');
          close();
        }}
      >
        {transfer ? `Hủy tải (${progressLabel(transfer) || 'đang bắt đầu'})` : 'Hủy tải (đang chờ)'}
      </MenuItem>
    );
  }
  return (
    <MenuItem
      icon={<ArrowDownToLine className="size-4" />}
      onSelect={() => {
        download(track);
        close();
      }}
    >
      Tải về để nghe offline
    </MenuItem>
  );
}

/** The "more" button on a track and the actions behind it. */
export function TrackMenu({ track, extra }: TrackMenuProps) {
  const popover = usePopover();
  const [picking, setPicking] = useState(false);
  const navigate = useNavigate();
  const favorite = useLibrary(isFavorite(track.id));
  const toggleFavorite = useLibrary((state) => state.toggleFavorite);
  const playNext = usePlayer((state) => state.playNext);
  const enqueue = usePlayer((state) => state.enqueue);
  const setExpanded = usePlayer((state) => state.setExpanded);
  // 'direct' when a track joins the room's queue at once, 'ask' when the host decides.
  const room = useRooms((state) =>
    state.live === null ? null : addsDirectly(state.live.room, state.userId) ? 'direct' : 'ask',
  );
  const sendToRoom = useRooms((state) => state.addTrack);
  // While following a room the listener's own queue is not what plays next.
  const ownQueue = usePlayer((state) => state.sharing !== 'following');

  const close = () => {
    popover.close();
    setPicking(false);
  };
  const artist = leadArtist(track.artist);

  return (
    <>
      <button
        type="button"
        onClick={popover.toggle}
        aria-haspopup="menu"
        aria-expanded={popover.open}
        aria-label={`Tùy chọn cho ${track.title}`}
        className="grid size-10 shrink-0 place-items-center rounded-full text-ink-3 transition-colors hover:bg-wash-strong hover:text-ink aria-expanded:bg-wash-strong aria-expanded:text-ink"
      >
        <MoreHorizontal aria-hidden="true" className="size-5" />
      </button>

      <Popover
        placement={popover.placement}
        trigger={popover.trigger}
        onClose={close}
        label={`Tùy chọn cho ${track.title}`}
        role={picking ? 'dialog' : 'menu'}
      >
        {picking ? (
          <PlaylistPicker track={track} onBack={() => setPicking(false)} onDone={close} />
        ) : (
          <>
            {room && (
              <MenuItem
                icon={<Radio className="size-4" />}
                onSelect={() => {
                  sendToRoom(track);
                  close();
                }}
              >
                {room === 'direct' ? 'Thêm vào hàng chờ phòng' : 'Đề xuất cho phòng'}
              </MenuItem>
            )}
            {ownQueue && (
              <>
                <MenuItem
                  icon={<ListStart className="size-4" />}
                  onSelect={() => {
                    playNext(track);
                    toast('Sẽ phát tiếp theo');
                    close();
                  }}
                >
                  Phát tiếp theo
                </MenuItem>
                <MenuItem
                  icon={<ListEnd className="size-4" />}
                  onSelect={() => {
                    enqueue(track);
                    toast('Đã thêm vào hàng chờ');
                    close();
                  }}
                >
                  Thêm vào hàng chờ
                </MenuItem>
              </>
            )}
            <MenuItem
              icon={favorite ? <HeartOff className="size-4" /> : <Heart className="size-4" />}
              onSelect={() => {
                toggleFavorite(track);
                toast(favorite ? 'Đã bỏ khỏi Yêu thích' : 'Đã thêm vào Yêu thích');
                close();
              }}
            >
              {favorite ? 'Bỏ yêu thích' : 'Yêu thích'}
            </MenuItem>
            <MenuItem icon={<ListPlus className="size-4" />} onSelect={() => setPicking(true)}>
              Thêm vào playlist…
            </MenuItem>
            <DownloadItem track={track} close={close} />
            {artist && (
              <MenuItem
                icon={<UserRound className="size-4" />}
                onSelect={() => {
                  close();
                  setExpanded(false);
                  void navigate(`/artist/name/${encodeURIComponent(artist)}`);
                }}
              >
                Đến nghệ sĩ {artist}
              </MenuItem>
            )}
            {extra?.(close)}
          </>
        )}
      </Popover>
    </>
  );
}
