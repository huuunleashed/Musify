import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { Link, Navigate, useParams } from 'react-router';
import { useAccount } from '@/account/store';
import { Artwork } from '@/design/Artwork';
import { EmptyState, Page, PageTitle, RowSkeletons } from '@/design/Page';
import { Glass } from '@/glass';
import { ApiError } from '@/lib/api';
import { fetchRoom } from '@/rooms/api';
import { normalizeRoomCode } from '@/rooms/protocol';
import { useRooms } from '@/rooms/store';
import { Lobby } from './Lobby';
import { RoomView } from './RoomView';

function Entering() {
  return (
    <Page title="Nghe chung">
      <p role="status" className="text-sm font-medium text-ink-2">
        Đang vào phòng…
      </p>
      <div aria-hidden="true" className="mt-3 h-14 animate-pulse rounded-2xl bg-wash" />
      <RowSkeletons count={4} />
    </Page>
  );
}

/** An invite link: what the room is, and one button to walk in. */
function Invite({ code }: { code: string }) {
  const user = useAccount((state) => state.user);
  const join = useRooms((state) => state.join);
  const error = useRooms((state) => state.error);
  const room = useQuery({
    queryKey: ['room', code],
    queryFn: ({ signal }) => fetchRoom(code, signal),
    staleTime: 0,
    // A closed room stays closed; only retry what might be the network.
    retry: (count, failure) =>
      !(failure instanceof ApiError && failure.status === 404) && count < 1,
  });

  if (room.isPending) return <Entering />;
  if (room.isError) {
    const closed = room.error instanceof ApiError && room.error.status === 404;
    return (
      <Page title="Nghe chung">
        <EmptyState
          title={closed ? 'Phòng này đã đóng' : 'Không mở được phòng'}
          hint={
            closed
              ? `Không còn phòng nào mang mã ${code}. Phòng đã kết thúc, hoặc mọi người đã rời đi.`
              : 'Không kết nối được tới máy chủ. Kiểm tra mạng rồi thử lại.'
          }
          action={
            <Link to="/rooms" className="font-semibold underline">
              Xem các phòng đang mở
            </Link>
          }
        />
      </Page>
    );
  }

  const { name, hostName, memberCount, track } = room.data;
  return (
    <Page title={name}>
      <PageTitle eyebrow={`${hostName} mời bạn nghe chung · phòng ${code}`}>{name}</PageTitle>
      <div className="mt-8 flex items-center gap-5">
        <Artwork
          url={track?.thumbnail || null}
          size="lg"
          className="size-24 shrink-0 rounded-2xl sm:size-32"
        />
        <div className="min-w-0">
          <p className="truncate text-lg font-semibold">
            {track ? track.title : 'Chưa phát bài nào'}
          </p>
          {track && <p className="truncate text-ink-2">{track.artist}</p>}
          <p className="mt-1 text-sm text-ink-3">{memberCount} người đang nghe</p>
        </div>
      </div>
      <div className="mt-8">
        {user ? (
          <Glass
            as="button"
            type="button"
            variant="tinted"
            onClick={() => join(code)}
            optics={{ bezel: 12, refraction: 16 }}
            className="inline-flex items-center rounded-full px-7 py-3 font-semibold text-on-accent transition-transform duration-150 active:scale-95"
          >
            Vào phòng
          </Glass>
        ) : (
          <p className="text-ink-2">
            <Link to="/account" className="font-semibold text-ink underline">
              Đăng nhập
            </Link>{' '}
            rồi mở lại link này để vào phòng.
          </p>
        )}
        {error && (
          <p role="alert" className="mt-4 text-warn">
            {error}
          </p>
        )}
      </div>
    </Page>
  );
}

/** `/rooms` and `/rooms/:code`: the room you are in, an invite, or the lobby. */
export default function RoomsPage() {
  const { code } = useParams();
  const live = useRooms((state) => state.live);
  // `userId` is only set once a room is actually being entered, not while one is being created.
  const entering = useRooms((state) => state.connection === 'connecting' && state.userId !== null);
  const wanted = code ? normalizeRoomCode(code) : '';

  // The room this page was showing. When it is left or closed while its own
  // address is open, go to the lobby instead of showing its invite again.
  const liveCode = live?.room.code ?? null;
  const [shown, setShown] = useState(liveCode);
  if (liveCode !== null && liveCode !== shown) setShown(liveCode);
  else if (liveCode === null && shown !== null && wanted !== shown) setShown(null);
  if (liveCode === null && shown !== null && wanted === shown) {
    return <Navigate to="/rooms" replace />;
  }

  if (live && (!wanted || wanted === live.room.code)) return <RoomView live={live} />;
  if (entering) return <Entering />;
  if (wanted) return <Invite code={wanted} />;
  return <Lobby />;
}
