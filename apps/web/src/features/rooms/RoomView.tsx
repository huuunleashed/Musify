import { Check, Link2, LogOut, ThumbsUp, X } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode, type SubmitEvent } from 'react';
import { Artwork } from '@/design/Artwork';
import { motionIsReduced } from '@/design/motion';
import { Page } from '@/design/Page';
import { Switch } from '@/design/Switch';
import { toast } from '@/design/toast';
import { Glass } from '@/glass';
import { useMediaQuery } from '@/lib/useMediaQuery';
import { usePlayer } from '@/player/store';
import { Avatar } from '@/rooms/Avatar';
import {
  canControl,
  fromRoomTrack,
  MAX_ROOM_NAME_LENGTH,
  type HistoryEntry,
  type Member,
  type Suggestion,
} from '@/rooms/protocol';
import { RoomQueue } from '@/rooms/RoomQueue';
import type { RoomState } from '@/rooms/state';
import { useRooms } from '@/rooms/store';
import { PlayingBars } from '@/tracks/TrackRow';
import { AddTracks } from './AddTracks';
import { Chat } from './Chat';

const QUIET =
  'inline-flex items-center gap-2 rounded-full bg-wash px-4 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong';
const ICON_BUTTON =
  'grid size-10 shrink-0 place-items-center rounded-full text-ink-2 transition-colors hover:bg-wash-strong hover:text-ink';
const HISTORY_SHOWN = 12;
const MEMBERS_SHOWN = 5;
const CLOCK = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit' });
const NO_SUGGESTIONS: Suggestion[] = [];
const NO_MEMBERS: Member[] = [];
const NO_HISTORY: HistoryEntry[] = [];

/** A button for something that cannot be taken back: the first press only arms it. */
function ConfirmButton({
  children,
  confirm,
  onConfirm,
  className,
}: {
  children: ReactNode;
  confirm: string;
  onConfirm: () => void;
  className: string;
}) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const timer = window.setTimeout(() => setArmed(false), 4000);
    return () => window.clearTimeout(timer);
  }, [armed]);
  return (
    <button
      type="button"
      onClick={() => {
        if (armed) onConfirm();
        setArmed(!armed);
      }}
      className={className}
    >
      {armed ? confirm : children}
    </button>
  );
}

async function invite(code: string, name: string): Promise<void> {
  const url = `${window.location.origin}/rooms/${code}`;
  try {
    // Phones get the system share sheet; elsewhere the link goes to the clipboard.
    if (typeof navigator.share === 'function' && window.matchMedia('(pointer: coarse)').matches) {
      await navigator.share({ title: name, text: `Nghe chung với mình trên Musify: ${name}`, url });
      return;
    }
    await navigator.clipboard.writeText(url);
    toast('Đã sao chép link mời');
  } catch (failure) {
    // Closing the share sheet is not a failure worth a message.
    if (failure instanceof DOMException && failure.name === 'AbortError') return;
    toast(`Mã phòng: ${code}`);
  }
}

function Header({ room }: { room: RoomState['room'] }) {
  const members = useRooms((state) => state.live?.members ?? NO_MEMBERS);
  const reconnecting = useRooms((state) => state.connection === 'reconnecting');
  const leave = useRooms((state) => state.leave);

  return (
    <header>
      <p className="text-sm font-medium text-ink-2">
        Phòng <span className="tabular">{room.code}</span> ·{' '}
        {room.isPublic ? 'công khai' : 'riêng tư'}
      </p>
      <h1 className="font-display mt-1 text-[clamp(2.25rem,6vw,4.25rem)] font-extrabold leading-[0.95] text-balance [overflow-wrap:anywhere]">
        {room.name}
      </h1>
      {reconnecting && (
        <p role="status" className="mt-3 text-sm text-warn">
          Mất kết nối, đang nối lại với phòng…
        </p>
      )}
      <div className="mt-5 flex flex-wrap items-center gap-x-4 gap-y-3">
        <span className="flex items-center">
          <span className="flex -space-x-2">
            {members.slice(0, MEMBERS_SHOWN).map((member) => (
              <Avatar
                key={member.id}
                person={member}
                className="size-9 text-xs ring-2 ring-canvas"
              />
            ))}
          </span>
          <span className="ml-3 text-sm text-ink-2">{members.length} người đang nghe</span>
        </span>
        <span className="flex flex-wrap gap-2">
          <button type="button" onClick={() => void invite(room.code, room.name)} className={QUIET}>
            <Link2 aria-hidden="true" className="size-4" />
            Mời bạn bè
          </button>
          <button type="button" onClick={leave} className={QUIET}>
            <LogOut aria-hidden="true" className="size-4" />
            Rời phòng
          </button>
        </span>
      </div>
    </header>
  );
}

/** What the room is listening to, and whether this listener is with it. */
function NowInRoom() {
  const track = useRooms((state) => state.live?.playback.track ?? null);
  const roomPlaying = useRooms((state) => state.live?.playback.isPlaying ?? false);
  const leads = useRooms(
    (state) => state.live !== null && canControl(state.live.room, state.userId),
  );
  const resync = useRooms((state) => state.resync);
  const hearing = usePlayer(
    (state) =>
      (state.status === 'playing' || state.status === 'loading') && state.current?.id === track?.id,
  );
  const setExpanded = usePlayer((state) => state.setExpanded);

  if (!track) {
    return (
      <section aria-label="Đang phát trong phòng" className="mt-10">
        <p className="font-display text-2xl font-bold">Phòng chưa phát bài nào</p>
        <p className="mt-2 text-ink-2">
          {leads
            ? 'Phát một bài bất kỳ trong Musify, cả phòng sẽ nghe cùng bạn.'
            : 'Chờ chủ phòng chọn bài, hoặc tìm một bài bên dưới để gửi cho phòng.'}
        </p>
      </section>
    );
  }

  return (
    <section aria-label="Đang phát trong phòng" className="mt-10 flex items-center gap-5">
      <button
        type="button"
        onClick={() => setExpanded(true)}
        aria-label={`Mở trình phát: ${track.title}`}
        className="shrink-0 rounded-2xl transition-transform duration-300 hover:scale-[1.03]"
      >
        <Artwork
          url={track.thumbnail || null}
          size="lg"
          className="size-24 rounded-2xl sm:size-32"
        />
      </button>
      <div className="min-w-0">
        <p className="font-display text-2xl font-bold leading-tight text-balance sm:text-3xl">
          {track.title}
        </p>
        <p className="mt-1 truncate text-ink-2">{track.artist}</p>
        <div className="mt-3 min-h-11" role="status">
          {roomPlaying && !hearing ? (
            <Glass
              as="button"
              type="button"
              variant="tinted"
              onClick={resync}
              optics={{ bezel: 12, refraction: 16 }}
              className="inline-flex items-center rounded-full px-5 py-2.5 text-sm font-semibold text-on-accent transition-transform duration-150 active:scale-95"
            >
              Nghe cùng phòng
            </Glass>
          ) : roomPlaying ? (
            <p className="flex items-center gap-2.5 pt-2.5 text-sm text-ink-2">
              <PlayingBars />
              {leads ? 'Cả phòng đang nghe theo bạn' : 'Bạn đang nghe cùng phòng'}
            </p>
          ) : (
            <p className="pt-2.5 text-sm text-ink-2">
              {leads ? 'Đang tạm dừng. Nhấn phát để cả phòng nghe tiếp.' : 'Phòng đang tạm dừng.'}
            </p>
          )}
        </div>
      </div>
    </section>
  );
}

function History() {
  const history = useRooms((state) => state.live?.history ?? NO_HISTORY);
  const currentId = useRooms((state) => state.live?.playback.track?.id);
  // The newest entry is the track that is on now.
  const played = history.filter((entry, index) => !(index === 0 && entry.track.id === currentId));
  const leads = useRooms(
    (state) => state.live !== null && canControl(state.live.room, state.userId),
  );
  const play = usePlayer((state) => state.play);
  if (played.length === 0) return null;
  return (
    <section className="mt-10">
      <h2 className="text-sm font-semibold text-ink-2">Đã phát</h2>
      <ol className="track-grid mt-2">
        {played.slice(0, HISTORY_SHOWN).map((entry) => {
          const row = (
            <>
              <Artwork url={entry.track.thumbnail || null} className="rounded-art" />
              <span className="min-w-0">
                <span className="block truncate text-sm font-medium">{entry.track.title}</span>
                <span className="block truncate text-xs text-ink-2">
                  {entry.track.artist}
                  {entry.playedBy && ` · ${entry.playedBy.name} phát`}
                </span>
              </span>
              <span className="tabular text-xs text-ink-3">{CLOCK.format(entry.playedAt)}</span>
            </>
          );
          const layout =
            'grid w-full grid-cols-[2.75rem_minmax(0,1fr)_auto] items-center gap-3 rounded-xl px-2 py-1.5 text-left';
          return (
            <li key={entry.id}>
              {leads ? (
                // Whoever leads the room can bring a track back for everyone.
                <button
                  type="button"
                  onClick={() => play(fromRoomTrack(entry.track))}
                  aria-label={`Phát lại ${entry.track.title} cho cả phòng`}
                  className={`${layout} transition-colors hover:bg-wash`}
                >
                  {row}
                </button>
              ) : (
                <div className={layout}>{row}</div>
              )}
            </li>
          );
        })}
      </ol>
    </section>
  );
}

function Suggestions() {
  const suggestions = useRooms((state) => state.live?.suggestions ?? NO_SUGGESTIONS);
  const userId = useRooms((state) => state.userId);
  const isHost = useRooms((state) => state.live?.room.hostUserId === state.userId);
  const needsApproval = useRooms((state) => state.live?.room.requireApprovalForRequests ?? true);
  const vote = useRooms((state) => state.vote);
  const approve = useRooms((state) => state.approve);
  const dismiss = useRooms((state) => state.dismiss);

  if (suggestions.length === 0) {
    return (
      <p className="text-ink-2">
        {needsApproval
          ? 'Chưa có đề xuất nào. Bài khách gửi sẽ chờ ở đây cho tới khi chủ phòng đồng ý.'
          : 'Phòng này không duyệt bài: bài mọi người gửi vào thẳng hàng chờ.'}
      </p>
    );
  }

  return (
    <ol className="track-grid">
      {suggestions.map((suggestion) => {
        const { track, by } = suggestion;
        const voted = userId !== null && suggestion.votes.includes(userId);
        return (
          <li key={suggestion.id} className="flex items-center gap-1 rounded-xl">
            <div className="grid min-w-0 flex-1 grid-cols-[2.75rem_minmax(0,1fr)] items-center gap-3 px-2 py-1.5">
              <Artwork url={track.thumbnail || null} className="rounded-art" />
              <span className="min-w-0">
                <span className="block truncate text-sm font-medium">{track.title}</span>
                <span className="block truncate text-xs text-ink-2">
                  {track.artist}
                  {by && ` · ${by.name} đề xuất`}
                </span>
                {suggestion.note && (
                  <span className="block truncate text-xs text-ink-3">“{suggestion.note}”</span>
                )}
              </span>
            </div>
            <button
              type="button"
              onClick={() => vote(suggestion.id)}
              aria-pressed={voted}
              aria-label={`Bình chọn cho ${track.title}, hiện có ${suggestion.votes.length} phiếu`}
              className={`tabular inline-flex h-10 shrink-0 items-center gap-1.5 rounded-full px-3 text-sm font-semibold transition-colors hover:bg-wash-strong ${
                voted ? 'text-accent' : 'text-ink-2'
              }`}
            >
              <ThumbsUp
                aria-hidden="true"
                className="size-4"
                fill={voted ? 'currentColor' : 'none'}
              />
              {suggestion.votes.length}
            </button>
            {isHost && (
              <button
                type="button"
                onClick={() => approve(suggestion.id)}
                aria-label={`Đồng ý cho ${track.title} vào hàng chờ`}
                className={ICON_BUTTON}
              >
                <Check aria-hidden="true" className="size-4" />
              </button>
            )}
            {(isHost || by?.id === userId) && (
              <button
                type="button"
                onClick={() => dismiss(suggestion.id)}
                aria-label={isHost ? `Từ chối ${track.title}` : `Rút đề xuất ${track.title}`}
                className={ICON_BUTTON}
              >
                <X aria-hidden="true" className="size-4" />
              </button>
            )}
          </li>
        );
      })}
    </ol>
  );
}

function People() {
  const members = useRooms((state) => state.live?.members ?? NO_MEMBERS);
  const userId = useRooms((state) => state.userId);
  const isHost = useRooms((state) => state.live?.room.hostUserId === state.userId);
  const transferHost = useRooms((state) => state.transferHost);

  return (
    <ul className="grid gap-x-8 grid-cols-[repeat(auto-fill,minmax(min(100%,22rem),1fr))]">
      {members.map((member) => (
        <li key={member.id} className="flex min-h-14 items-center gap-3 px-2 py-1.5">
          <Avatar person={member} className="size-10 text-sm" />
          <span className="min-w-0 flex-1">
            <span className="block truncate font-medium">
              {member.name}
              {member.id === userId && <span className="text-ink-2"> (bạn)</span>}
            </span>
            {member.isHost && <span className="block text-xs text-ink-2">Chủ phòng</span>}
          </span>
          {isHost && member.id !== userId && (
            <ConfirmButton
              confirm="Nhấn lần nữa để trao"
              onConfirm={() => transferHost(member.id)}
              className="shrink-0 rounded-full bg-wash px-3.5 py-2 text-sm font-medium transition-colors hover:bg-wash-strong"
            >
              Trao quyền chủ phòng
            </ConfirmButton>
          )}
        </li>
      ))}
    </ul>
  );
}

function Settings({ room }: { room: RoomState['room'] }) {
  const updateSettings = useRooms((state) => state.updateSettings);
  const end = useRooms((state) => state.end);
  const [name, setName] = useState(room.name);
  const changed = name.trim() !== '' && name.trim() !== room.name;

  const rename = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (changed) updateSettings({ name: name.trim() });
  };

  return (
    <div className="grid gap-x-12 gap-y-4 grid-cols-[repeat(auto-fill,minmax(min(100%,22rem),1fr))]">
      <form onSubmit={rename} className="flex gap-2">
        <input
          value={name}
          onChange={(event) => setName(event.target.value)}
          aria-label="Tên phòng"
          maxLength={MAX_ROOM_NAME_LENGTH}
          className="min-w-0 flex-1 rounded-full bg-wash px-5 py-3 placeholder:text-ink-3 focus:bg-wash-strong"
        />
        <button
          type="submit"
          disabled={!changed}
          className="shrink-0 rounded-full bg-ink px-5 py-3 font-semibold text-on-ink disabled:opacity-40"
        >
          Đổi tên
        </button>
      </form>
      <Switch
        label="Công khai"
        hint="Ai cũng thấy phòng trong danh sách. Tắt đi thì chỉ vào được bằng mã."
        checked={room.isPublic}
        onChange={(isPublic) => updateSettings({ isPublic })}
      />
      <Switch
        label="Khách được điều khiển"
        hint="Mọi người đều phát, dừng, tua và chuyển bài được."
        checked={room.allowGuestControl}
        onChange={(allowGuestControl) => updateSettings({ allowGuestControl })}
      />
      <Switch
        label="Duyệt bài của khách"
        hint="Bài khách gửi nằm ở mục Đề xuất cho tới khi bạn đồng ý."
        checked={room.requireApprovalForRequests}
        onChange={(requireApprovalForRequests) => updateSettings({ requireApprovalForRequests })}
      />
      <ConfirmButton
        confirm="Nhấn lần nữa: phòng sẽ đóng với mọi người"
        onConfirm={end}
        className="rounded-full bg-wash px-5 py-2.5 text-sm font-semibold text-danger transition-colors hover:bg-wash-strong"
      >
        Kết thúc phòng
      </ConfirmButton>
    </div>
  );
}

type Tab = 'queue' | 'suggestions' | 'chat' | 'people' | 'settings';

/** Inside a room: what is on, what is next, who is here, and the conversation. */
export function RoomView({ live }: { live: RoomState }) {
  const { room } = live;
  const isHost = useRooms((state) => state.live?.room.hostUserId === state.userId);
  const unread = useRooms((state) => state.unread);
  // Wide screens keep the conversation beside everything else; phones give it a tab.
  const wide = useMediaQuery('(min-width: 1024px)');
  const [chosen, setChosen] = useState<Tab>('queue');

  const tabs: { id: Tab; label: string }[] = [
    { id: 'queue', label: `Hàng chờ${live.queue.length > 0 ? ` · ${live.queue.length}` : ''}` },
    {
      id: 'suggestions',
      label: `Đề xuất${live.suggestions.length > 0 ? ` · ${live.suggestions.length}` : ''}`,
    },
    ...(wide
      ? []
      : [{ id: 'chat' as const, label: `Trò chuyện${unread > 0 ? ` · ${unread} mới` : ''}` }]),
    { id: 'people', label: `Mọi người · ${live.members.length}` },
    ...(isHost ? [{ id: 'settings' as const, label: 'Cài đặt' }] : []),
  ];
  // The chosen tab can disappear: the window widens, or the host role moves on.
  const tab = tabs.some((item) => item.id === chosen) ? chosen : 'queue';

  // On a phone the conversation takes the whole screen below the tabs, so bring the
  // tabs to the top: the newest line and the message field are then both in view.
  const tabRow = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (tab !== 'chat' || !tabRow.current) return;
    const calm = motionIsReduced();
    window.scrollTo({
      top: tabRow.current.getBoundingClientRect().top + window.scrollY - 12,
      behavior: calm ? 'auto' : 'smooth',
    });
  }, [tab]);

  return (
    <Page title={room.name}>
      {/* The conversation column starts level with the title, so it is whole without scrolling. */}
      <div className="grid gap-x-12 gap-y-10 lg:grid-cols-[minmax(0,1fr)_22rem] xl:grid-cols-[minmax(0,1fr)_26rem] 2xl:gap-x-16 2xl:grid-cols-[minmax(0,1fr)_32rem]">
        <div className="min-w-0">
          <Header room={room} />
          <NowInRoom />

          <div
            ref={tabRow}
            role="group"
            aria-label="Nội dung của phòng"
            className="scrollbar-none -mx-4 mt-10 flex gap-1 overflow-x-auto px-4 sm:mx-0 sm:px-0"
          >
            {tabs.map((item) => (
              <button
                key={item.id}
                type="button"
                aria-pressed={tab === item.id}
                onClick={() => setChosen(item.id)}
                className={`shrink-0 whitespace-nowrap rounded-full px-4 py-2 text-sm font-medium transition-colors ${
                  tab === item.id ? 'bg-ink text-on-ink' : 'bg-wash text-ink-2 hover:text-ink'
                }`}
              >
                {item.label}
              </button>
            ))}
          </div>

          <div className="mt-6">
            {tab === 'queue' && (
              <>
                <AddTracks />
                <div className="mt-6">
                  <RoomQueue />
                </div>
                <History />
              </>
            )}
            {tab === 'suggestions' && <Suggestions />}
            {/* Window height less the tab row above and the dock and nav below. */}
            {tab === 'chat' && <Chat className="h-[calc(100dvh-16.5rem)] min-h-64" />}
            {tab === 'people' && <People />}
            {tab === 'settings' && <Settings room={room} />}
          </div>
        </div>

        {wide && (
          <aside aria-label="Trò chuyện" className="sticky top-28 self-start">
            <h2 className="text-sm font-semibold text-ink-2">Trò chuyện</h2>
            {/* Tall enough to fill the window between the nav and the player dock. */}
            <Chat className="mt-2 h-[calc(100dvh-16rem)] min-h-64" />
          </aside>
        )}
      </div>
    </Page>
  );
}
