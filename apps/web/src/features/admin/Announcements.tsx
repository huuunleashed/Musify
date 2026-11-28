import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Pencil, Send, Trash2, Wrench } from 'lucide-react';
import { useState, type SubmitEvent } from 'react';
import {
  isMaintenance,
  LEVEL_LABEL,
  markMaintenance,
  NOTICE_LEVELS,
  noticeTitle,
  withoutTags,
  type NoticeLevel,
} from '@/account/notices';
import { LevelBadge } from '@/account/LevelBadge';
import { Dialog } from '@/design/Dialog';
import { EmptyState, ErrorNotice } from '@/design/Page';
import { Segmented } from '@/design/Segmented';
import { Switch } from '@/design/Switch';
import { toast } from '@/design/toast';
import {
  createAnnouncement,
  deleteAnnouncement,
  fetchAnnouncements,
  fetchUsers,
  updateAnnouncement,
} from './api';
import { COUNT, formatWhen, nameOf, type Announcement, type ManagedUser } from './model';
import {
  BUTTON,
  DANGER,
  Field,
  ICON_BUTTON,
  PRIMARY,
  Problem,
  Section,
  Select,
  TextArea,
} from './ui';

const LEVEL_OPTIONS = NOTICE_LEVELS.map((level) => ({ value: level, label: LEVEL_LABEL[level] }));

function useRefresh() {
  const client = useQueryClient();
  return () => void client.invalidateQueries({ queryKey: ['admin', 'announcements'] });
}

function Composer({ users }: { users: ManagedUser[] }) {
  const refresh = useRefresh();
  const [title, setTitle] = useState('');
  const [message, setMessage] = useState('');
  const [level, setLevel] = useState<NoticeLevel>('info');
  const [target, setTarget] = useState('all');
  const [maintenance, setMaintenance] = useState(false);
  const everyone = target === 'all';
  const send = useMutation({
    mutationFn: () =>
      createAnnouncement({
        title: maintenance && everyone ? markMaintenance(title) : title.trim(),
        message: message.trim(),
        level,
        targetUserId: everyone ? null : target,
      }),
    onSuccess: () => {
      refresh();
      toast(everyone ? 'Đã gửi thông báo tới mọi người' : 'Đã gửi thông báo');
      setTitle('');
      setMessage('');
      setLevel('info');
      setMaintenance(false);
    },
  });
  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    send.mutate();
  };
  const recipients = users.filter((user) => user.status === 'approved');

  return (
    <form onSubmit={submit} className="space-y-4 rounded-3xl bg-wash p-5 sm:p-6">
      <Field
        label="Tiêu đề"
        value={title}
        onChange={(event) => setTitle(event.target.value)}
        maxLength={140}
        required
      />
      <TextArea
        label="Nội dung"
        value={message}
        onChange={(event) => setMessage(event.target.value)}
        maxLength={2000}
        required
      />
      <div className="space-y-4">
        <Segmented label="Mức độ" value={level} options={LEVEL_OPTIONS} onChange={setLevel} />
        <Select label="Gửi tới" value={target} onChange={(event) => setTarget(event.target.value)}>
          <option value="all">Mọi người</option>
          {recipients.map((user) => (
            <option key={user.id} value={user.id}>
              {nameOf(user)} · {user.email}
            </option>
          ))}
        </Select>
      </div>
      {everyone && (
        <Switch
          label="Thông báo bảo trì"
          hint="Hiện thêm một dải báo ở đầu ứng dụng cho mọi người, kể cả người chưa đăng nhập, cho tới khi bạn tắt thông báo này."
          checked={maintenance}
          onChange={setMaintenance}
        />
      )}
      <Problem error={send.error} />
      <div className="flex justify-end">
        <button type="submit" disabled={send.isPending} className={PRIMARY}>
          <Send aria-hidden="true" className="size-4" />
          {send.isPending ? 'Đang gửi…' : 'Gửi thông báo'}
        </button>
      </div>
    </form>
  );
}

function EditDialog({ item, onClose }: { item: Announcement; onClose: () => void }) {
  const refresh = useRefresh();
  const maintenance = isMaintenance(item);
  const [title, setTitle] = useState(withoutTags(item.title));
  const [message, setMessage] = useState(item.message);
  const [level, setLevel] = useState(item.level);
  const save = useMutation({
    mutationFn: () =>
      updateAnnouncement(item.id, {
        // The tag stays: editing the words must not end a maintenance notice.
        title: maintenance ? markMaintenance(title) : title.trim(),
        message: message.trim(),
        level,
      }),
    onSuccess: () => {
      refresh();
      toast('Đã lưu thông báo');
      onClose();
    },
  });
  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    save.mutate();
  };
  return (
    <Dialog open onClose={onClose} dismissable={!save.isPending} title="Sửa thông báo" wide>
      <form onSubmit={submit} className="space-y-4">
        <Field
          label="Tiêu đề"
          value={title}
          onChange={(event) => setTitle(event.target.value)}
          maxLength={140}
          required
        />
        <TextArea
          label="Nội dung"
          value={message}
          onChange={(event) => setMessage(event.target.value)}
          maxLength={2000}
          required
        />
        <Segmented label="Mức độ" value={level} options={LEVEL_OPTIONS} onChange={setLevel} />
        <p className="text-xs text-ink-3">
          Ai đã đọc sẽ không thấy lại. Muốn mọi người đọc lại, hãy gửi một thông báo mới.
        </p>
        <Problem error={save.error} />
        <div className="flex flex-wrap justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} disabled={save.isPending} className={BUTTON}>
            Huỷ
          </button>
          <button type="submit" disabled={save.isPending} className={PRIMARY}>
            {save.isPending ? 'Đang lưu…' : 'Lưu'}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function DeleteDialog({ item, onClose }: { item: Announcement; onClose: () => void }) {
  const refresh = useRefresh();
  const remove = useMutation({
    mutationFn: () => deleteAnnouncement(item.id),
    onSuccess: () => {
      refresh();
      toast('Đã xóa thông báo');
      onClose();
    },
  });
  return (
    <Dialog
      open
      onClose={onClose}
      dismissable={!remove.isPending}
      title="Xóa thông báo này?"
      description={`“${noticeTitle(item)}” biến mất khỏi hộp thư của những ai chưa đọc.`}
    >
      <Problem error={remove.error} />
      <div className="flex flex-wrap justify-end gap-2 pt-2">
        <button type="button" onClick={onClose} disabled={remove.isPending} className={BUTTON}>
          Giữ lại
        </button>
        <button
          type="button"
          onClick={() => remove.mutate()}
          disabled={remove.isPending}
          className={DANGER}
        >
          {remove.isPending ? 'Đang xóa…' : 'Xóa'}
        </button>
      </div>
    </Dialog>
  );
}

function Item({
  item,
  recipient,
  onEdit,
  onDelete,
}: {
  item: Announcement;
  recipient: string;
  onEdit: () => void;
  onDelete: () => void;
}) {
  const refresh = useRefresh();
  const toggle = useMutation({
    mutationFn: (isActive: boolean) => updateAnnouncement(item.id, { isActive }),
    onSuccess: refresh,
  });
  const maintenance = isMaintenance(item);
  return (
    <li
      className={`rounded-3xl bg-wash p-5 transition-opacity ${item.isActive ? '' : 'opacity-60'}`}
    >
      <div className="flex flex-wrap items-center gap-2">
        <LevelBadge level={item.level} />
        {maintenance && (
          <span className="inline-flex items-center gap-1 rounded-full bg-warn/15 px-2.5 py-0.5 text-xs font-semibold text-warn">
            <Wrench aria-hidden="true" className="size-3" />
            Bảo trì
          </span>
        )}
        <span className="text-sm text-ink-3">
          {recipient} · {formatWhen(item.createdAt)}
        </span>
      </div>
      <h3 className="mt-3 font-semibold [overflow-wrap:anywhere]">{noticeTitle(item)}</h3>
      <p className="mt-1 line-clamp-4 whitespace-pre-line text-sm text-ink-2 [overflow-wrap:anywhere]">
        {item.message}
      </p>
      <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
        <p className="text-sm text-ink-3">
          <span className="tabular">{COUNT.format(item.readCount)}</span> người đã đọc
          {item.createdBy && ` · ${item.createdBy}`}
        </p>
        <div className="flex items-center gap-1">
          <div className="w-44">
            <Switch
              label={item.isActive ? 'Đang hiện' : 'Đã tắt'}
              checked={item.isActive}
              onChange={(next) => toggle.mutate(next)}
            />
          </div>
          <button type="button" onClick={onEdit} aria-label="Sửa thông báo" className={ICON_BUTTON}>
            <Pencil aria-hidden="true" className="size-4" />
          </button>
          <button
            type="button"
            onClick={onDelete}
            aria-label="Xóa thông báo"
            className={ICON_BUTTON}
          >
            <Trash2 aria-hidden="true" className="size-4" />
          </button>
        </div>
      </div>
      <Problem error={toggle.error} />
    </li>
  );
}

export function Announcements() {
  const list = useQuery({
    queryKey: ['admin', 'announcements'],
    queryFn: ({ signal }) => fetchAnnouncements(signal),
  });
  const users = useQuery({
    queryKey: ['admin', 'users'],
    queryFn: ({ signal }) => fetchUsers(signal),
  });
  const [editing, setEditing] = useState<{ kind: 'edit' | 'delete'; item: Announcement } | null>(
    null,
  );
  const names = new Map((users.data ?? []).map((user) => [user.id, nameOf(user)]));
  const recipient = (item: Announcement) =>
    item.targetUserId === null ? 'Mọi người' : `Gửi ${names.get(item.targetUserId) ?? 'một người'}`;

  return (
    <div className="grid gap-x-12 gap-y-12 xl:grid-cols-[minmax(0,28rem)_minmax(0,1fr)]">
      <Section title="Soạn thông báo">
        <Composer users={users.data ?? []} />
      </Section>
      <Section title="Đã gửi">
        {list.isPending ? (
          <div aria-hidden="true" className="h-48 animate-pulse rounded-3xl bg-wash" />
        ) : list.isError ? (
          <ErrorNotice
            title="Không tải được thông báo"
            error={list.error}
            onRetry={() => void list.refetch()}
          />
        ) : list.data.length === 0 ? (
          <EmptyState
            title="Chưa gửi thông báo nào"
            hint="Người nghe thấy thông báo khi mở ứng dụng, và trong chuông thông báo."
          />
        ) : (
          <ul className="grid gap-4 2xl:grid-cols-2">
            {list.data.map((item) => (
              <Item
                key={item.id}
                item={item}
                recipient={recipient(item)}
                onEdit={() => setEditing({ kind: 'edit', item })}
                onDelete={() => setEditing({ kind: 'delete', item })}
              />
            ))}
          </ul>
        )}
      </Section>
      {editing?.kind === 'edit' && (
        <EditDialog item={editing.item} onClose={() => setEditing(null)} />
      )}
      {editing?.kind === 'delete' && (
        <DeleteDialog item={editing.item} onClose={() => setEditing(null)} />
      )}
    </div>
  );
}
