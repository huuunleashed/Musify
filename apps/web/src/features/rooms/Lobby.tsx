import { useQuery } from '@tanstack/react-query';
import { ArrowRight, Plus } from 'lucide-react';
import { useState, type SubmitEvent } from 'react';
import { Link } from 'react-router';
import { displayName } from '@/account/model';
import { useAccount } from '@/account/store';
import { Artwork } from '@/design/Artwork';
import { ErrorNotice, Page, PageTitle, RowSkeletons } from '@/design/Page';
import { Switch } from '@/design/Switch';
import { Glass } from '@/glass';
import { fetchRooms } from '@/rooms/api';
import { codeFromInvite, MAX_ROOM_NAME_LENGTH, type RoomSummary } from '@/rooms/protocol';
import { useRooms } from '@/rooms/store';
import { PlayingBars } from '@/tracks/TrackRow';

/** How often the list of open rooms is refreshed while the lobby is on screen. */
const REFRESH_MS = 15_000;
const FIELD = 'min-w-0 rounded-full bg-wash px-5 py-3 placeholder:text-ink-3 focus:bg-wash-strong';

function JoinByCode() {
  const join = useRooms((state) => state.join);
  const [code, setCode] = useState('');
  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    // A pasted invite link works as well as the bare code.
    join(codeFromInvite(code));
  };
  return (
    <form onSubmit={submit} className="flex min-w-64 flex-1 gap-2">
      <input
        value={code}
        onChange={(event) => setCode(event.target.value)}
        placeholder="Mã phòng, ví dụ AUR-123"
        aria-label="Mã phòng hoặc link mời"
        autoCapitalize="characters"
        autoComplete="off"
        spellCheck={false}
        className={`${FIELD} flex-1`}
      />
      <button
        type="submit"
        disabled={!code.trim()}
        className="inline-flex shrink-0 items-center gap-2 rounded-full bg-ink px-5 py-3 font-semibold text-on-ink disabled:opacity-40"
      >
        Vào
        <ArrowRight aria-hidden="true" className="size-4" />
      </button>
    </form>
  );
}

function OpenRoomForm({ hostName }: { hostName: string }) {
  const open = useRooms((state) => state.open);
  const connecting = useRooms((state) => state.connection === 'connecting');
  const fallbackName = `Phòng của ${hostName}`;
  const [name, setName] = useState('');
  const [isPublic, setPublic] = useState(true);
  const [allowGuestControl, setGuestControl] = useState(false);
  const [requireApprovalForRequests, setApproval] = useState(true);

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    void open({
      name: name.trim() || fallbackName,
      isPublic,
      allowGuestControl,
      requireApprovalForRequests,
    });
  };

  return (
    <form onSubmit={submit} className="mt-6 space-y-4">
      <input
        value={name}
        onChange={(event) => setName(event.target.value)}
        placeholder={fallbackName}
        aria-label="Tên phòng"
        maxLength={MAX_ROOM_NAME_LENGTH}
        className={`${FIELD} w-full`}
      />
      <Switch
        label="Công khai"
        hint="Ai cũng thấy phòng trong danh sách. Tắt đi thì chỉ vào được bằng mã."
        checked={isPublic}
        onChange={setPublic}
      />
      <Switch
        label="Khách được điều khiển"
        hint="Mọi người đều phát, dừng, tua và chuyển bài được."
        checked={allowGuestControl}
        onChange={setGuestControl}
      />
      <Switch
        label="Duyệt bài của khách"
        hint="Bài khách gửi nằm ở mục Đề xuất cho tới khi bạn đồng ý."
        checked={requireApprovalForRequests}
        onChange={setApproval}
      />
      <Glass
        as="button"
        type="submit"
        variant="tinted"
        disabled={connecting}
        optics={{ bezel: 12, refraction: 16 }}
        className="inline-flex items-center gap-2 rounded-full px-6 py-3 font-semibold text-on-accent transition-transform duration-150 active:scale-95 disabled:opacity-60"
      >
        {connecting ? 'Đang mở phòng…' : 'Mở phòng'}
      </Glass>
    </form>
  );
}

function RoomRow({ room, canJoin }: { room: RoomSummary; canJoin: boolean }) {
  const join = useRooms((state) => state.join);
  const body = (
    <>
      <Artwork url={room.track?.thumbnail || null} className="size-16 shrink-0 rounded-art" />
      <span className="min-w-0 flex-1">
        <span className="block truncate font-semibold">{room.name}</span>
        <span className="block truncate text-sm text-ink-2">
          {room.track ? `${room.track.title} · ${room.track.artist}` : 'Chưa phát bài nào'}
        </span>
        <span className="block truncate text-xs text-ink-3">
          {room.hostName} · {room.memberCount} người đang nghe
        </span>
      </span>
      {room.isPlaying && <PlayingBars />}
    </>
  );
  const className =
    'flex w-full items-center gap-4 rounded-2xl p-2 pr-4 text-left transition-colors hover:bg-wash';
  return (
    <li>
      {canJoin ? (
        <button type="button" onClick={() => join(room.code)} className={className}>
          {body}
        </button>
      ) : (
        // Signed out: the invite page says what the room is and asks for a sign-in.
        <Link to={`/rooms/${room.code}`} className={className}>
          {body}
        </Link>
      )}
    </li>
  );
}

function OpenRooms({ canJoin }: { canJoin: boolean }) {
  const rooms = useQuery({
    queryKey: ['rooms'],
    queryFn: ({ signal }) => fetchRooms(signal),
    refetchInterval: REFRESH_MS,
    staleTime: 0,
  });

  return (
    <section className="min-w-0">
      <h2 className="font-display text-2xl font-bold">Phòng đang mở</h2>
      {rooms.isPending ? (
        <RowSkeletons count={3} />
      ) : rooms.isError ? (
        <ErrorNotice
          title="Không tải được danh sách phòng"
          error={rooms.error}
          onRetry={() => void rooms.refetch()}
        />
      ) : rooms.data.length === 0 ? (
        <p className="mt-3 text-ink-2">
          Chưa có phòng công khai nào. Mở một phòng và gửi mã cho bạn bè để cùng nghe.
        </p>
      ) : (
        <ul className="mt-4 grid gap-x-8 grid-cols-[repeat(auto-fill,minmax(min(100%,24rem),1fr))]">
          {rooms.data.map((room) => (
            <RoomRow key={room.code} room={room} canJoin={canJoin} />
          ))}
        </ul>
      )}
    </section>
  );
}

/** Where a listener who is not in a room chooses one, or opens their own. */
export function Lobby() {
  const user = useAccount((state) => state.user);
  const restoring = useAccount((state) => state.status === 'restoring');
  const error = useRooms((state) => state.error);
  const [opening, setOpening] = useState(false);

  return (
    <Page title="Nghe chung">
      <PageTitle eyebrow="Cùng một bài, cùng một nhịp, mỗi người một nơi">Nghe chung</PageTitle>

      {/* Wide screens: opening or joining a room on the left, the rooms that are open beside it. */}
      <div className="mt-8 grid gap-x-16 gap-y-12 lg:grid-cols-[minmax(0,26rem)_minmax(0,1fr)]">
        <div className="min-w-0">
          {user ? (
            <div className="flex flex-wrap gap-3">
              <button
                type="button"
                onClick={() => setOpening((value) => !value)}
                aria-expanded={opening}
                className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong aria-expanded:bg-wash-strong"
              >
                <Plus
                  aria-hidden="true"
                  className={`size-4 transition-transform duration-200 ${opening ? 'rotate-45' : ''}`}
                />
                Phòng mới
              </button>
              <JoinByCode />
            </div>
          ) : (
            !restoring && (
              <p className="text-ink-2">
                Phòng nghe chung cần biết bạn là ai.{' '}
                <Link to="/account" className="font-semibold text-ink underline">
                  Đăng nhập
                </Link>{' '}
                để mở phòng hoặc vào phòng của người khác.
              </p>
            )
          )}

          {error && (
            <p role="alert" className="mt-4 text-warn">
              {error}
            </p>
          )}
          {user && opening && <OpenRoomForm hostName={displayName(user)} />}
        </div>

        <OpenRooms canJoin={user !== null} />
      </div>
    </Page>
  );
}
