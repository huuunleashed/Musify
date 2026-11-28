import { Radio } from 'lucide-react';
import type { Track } from '@/lib/api';
import { addsDirectly } from './protocol';
import { useRooms } from './store';

/**
 * Sends a whole list to the room's shared queue. Only there for members whose
 * tracks go straight into the queue; anyone else suggests tracks one at a time.
 */
export function SendListToRoom({ tracks, name }: { tracks: Track[]; name: string }) {
  const direct = useRooms(
    (state) => state.live !== null && addsDirectly(state.live.room, state.userId),
  );
  const addTracks = useRooms((state) => state.addTracks);
  if (!direct || tracks.length === 0) return null;
  return (
    <button
      type="button"
      onClick={() => addTracks(tracks, name)}
      className="inline-flex items-center gap-2 rounded-full bg-wash px-5 py-3 font-semibold transition-colors hover:bg-wash-strong"
    >
      <Radio aria-hidden="true" className="size-4" />
      Thêm vào hàng chờ phòng
    </button>
  );
}
