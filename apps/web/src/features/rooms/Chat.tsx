import { SendHorizontal } from 'lucide-react';
import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type SubmitEvent,
} from 'react';
import { Avatar } from '@/rooms/Avatar';
import { completeMention, mentionAt, mentionCandidates } from '@/rooms/mentions';
import { MAX_CHAT_LENGTH, type ChatMessage, type Member } from '@/rooms/protocol';
import { withoutBlips } from '@/rooms/state';
import { useRooms } from '@/rooms/store';

const NO_MESSAGES: ChatMessage[] = [];
const NO_MEMBERS: Member[] = [];
const CLOCK = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit' });
/** Within this many px of the bottom counts as "reading the latest". */
const PINNED_SLACK = 48;

function Line({
  message,
  mine,
  addressed,
}: {
  message: ChatMessage;
  mine: boolean;
  addressed: boolean;
}) {
  if (message.type === 'system' || !message.user) {
    return <li className="py-1.5 text-center text-xs text-ink-3">{message.text}</li>;
  }
  return (
    <li className={`flex gap-2.5 rounded-2xl px-2 py-1.5 ${addressed ? 'bg-wash' : ''}`}>
      <Avatar person={message.user} className="mt-0.5 size-8 text-[0.6875rem]" />
      <div className="min-w-0">
        <p className="text-xs text-ink-2">
          <span className="font-semibold text-ink">{mine ? 'Bạn' : message.user.name}</span>
          {message.user.isHost && ' · chủ phòng'}
          <span className="tabular"> · {CLOCK.format(message.createdAt)}</span>
        </p>
        <p className="whitespace-pre-wrap text-sm [overflow-wrap:anywhere]">{message.text}</p>
      </div>
    </li>
  );
}

/** The message field. Typing "@" offers the people in the room. */
function Composer({ onSent }: { onSent: () => void }) {
  const members = useRooms((state) => state.live?.members ?? NO_MEMBERS);
  const userId = useRooms((state) => state.userId);
  const say = useRooms((state) => state.say);
  const [draft, setDraft] = useState('');
  const [caret, setCaret] = useState(0);
  const [picked, setPicked] = useState(0);
  /** The text the list was closed on with Escape; it stays closed until the text changes. */
  const [closedOn, setClosedOn] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  /** Where to put the caret once the completed text has rendered. */
  const pendingCaret = useRef<number | null>(null);
  const listId = useId();

  const mention = closedOn === draft ? null : mentionAt(draft, caret);
  const candidates = mention ? mentionCandidates(members, mention.query, userId) : [];
  const open = mention !== null && candidates.length > 0;
  const active = Math.min(picked, candidates.length - 1);

  useEffect(() => {
    if (pendingCaret.current === null) return;
    input.current?.setSelectionRange(pendingCaret.current, pendingCaret.current);
    pendingCaret.current = null;
  }, [draft]);

  const complete = (name: string) => {
    if (!mention) return;
    const next = completeMention(draft, mention, caret, name);
    pendingCaret.current = next.caret;
    setDraft(next.text.slice(0, MAX_CHAT_LENGTH));
    setCaret(next.caret);
    setPicked(0);
    input.current?.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (!open) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const step = event.key === 'ArrowDown' ? 1 : -1;
      setPicked((active + step + candidates.length) % candidates.length);
    } else if (event.key === 'Enter' || event.key === 'Tab') {
      const choice = candidates[active];
      if (!choice) return;
      event.preventDefault();
      complete(choice.name);
    } else if (event.key === 'Escape') {
      // Only the list closes; the Escape must not reach the rest of the app.
      event.preventDefault();
      event.stopPropagation();
      setClosedOn(draft);
    }
  };

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!say(draft)) return;
    setDraft('');
    setCaret(0);
    onSent();
  };

  return (
    <form onSubmit={submit} className="relative mt-3 flex gap-2">
      {open && (
        <ul
          id={listId}
          role="listbox"
          aria-label="Người trong phòng"
          className="absolute inset-x-0 bottom-full z-10 mb-2 rounded-2xl bg-surface p-1 shadow-[0_18px_40px_-18px_rgb(0_0_0/0.7)]"
        >
          {candidates.map((member, index) => (
            <li
              key={member.id}
              id={`${listId}-${member.id}`}
              role="option"
              aria-selected={index === active}
              // Keep the caret in the field: a mouse press would otherwise take focus first.
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => complete(member.name)}
              className={`flex min-h-11 cursor-pointer items-center gap-2.5 rounded-xl px-2.5 text-sm font-medium ${
                index === active ? 'bg-wash-strong' : ''
              }`}
            >
              <Avatar person={member} className="size-7 text-[0.625rem]" />
              <span className="min-w-0 truncate">{member.name}</span>
              {member.isHost && <span className="text-xs text-ink-2">chủ phòng</span>}
            </li>
          ))}
        </ul>
      )}
      <input
        ref={input}
        value={draft}
        onChange={(event) => {
          setDraft(event.target.value);
          setCaret(event.target.selectionStart ?? event.target.value.length);
          setPicked(0);
        }}
        onSelect={(event) => setCaret(event.currentTarget.selectionStart ?? 0)}
        onKeyDown={onKeyDown}
        placeholder="Nhắn cho cả phòng, @ để gọi tên"
        aria-label="Tin nhắn"
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-activedescendant={
          open && candidates[active] ? `${listId}-${candidates[active].id}` : undefined
        }
        maxLength={MAX_CHAT_LENGTH}
        autoComplete="off"
        enterKeyHint="send"
        className="min-w-0 flex-1 rounded-full bg-wash px-5 py-3 placeholder:text-ink-3 focus:bg-wash-strong"
      />
      <button
        type="submit"
        disabled={!draft.trim()}
        aria-label="Gửi tin nhắn"
        className="grid size-12 shrink-0 place-items-center rounded-full bg-ink text-on-ink disabled:opacity-40"
      >
        <SendHorizontal aria-hidden="true" className="size-5" />
      </button>
    </form>
  );
}

/** The room's conversation. Follows new lines unless the reader has scrolled back. */
export function Chat({ className = '' }: { className?: string }) {
  const everything = useRooms((state) => state.live?.messages ?? NO_MESSAGES);
  const messages = useMemo(() => withoutBlips(everything), [everything]);
  const userId = useRooms((state) => state.userId);
  const setChatVisible = useRooms((state) => state.setChatVisible);
  const scroller = useRef<HTMLDivElement>(null);
  const pinned = useRef(true);

  useEffect(() => {
    setChatVisible(true);
    return () => setChatVisible(false);
  }, [setChatVisible]);

  useEffect(() => {
    const element = scroller.current;
    // Only this box moves; `scrollIntoView` would drag the whole page along.
    if (element && pinned.current) element.scrollTop = element.scrollHeight;
  }, [messages]);

  return (
    <div className={`flex min-h-0 flex-col ${className}`}>
      <div
        ref={scroller}
        role="log"
        aria-label="Trò chuyện trong phòng"
        tabIndex={0}
        onScroll={(event) => {
          const { scrollHeight, scrollTop, clientHeight } = event.currentTarget;
          pinned.current = scrollHeight - scrollTop - clientHeight < PINNED_SLACK;
        }}
        className="scrollbar-none min-h-0 flex-1 overflow-y-auto overscroll-contain rounded-2xl"
      >
        <ol>
          {messages.map((message) => (
            <Line
              key={message.id}
              message={message}
              mine={message.user?.id === userId}
              addressed={userId !== null && message.mentions.includes(userId)}
            />
          ))}
        </ol>
      </div>
      <Composer
        onSent={() => {
          pinned.current = true;
        }}
      />
    </div>
  );
}
