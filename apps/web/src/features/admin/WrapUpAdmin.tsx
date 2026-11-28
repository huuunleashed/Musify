import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Eye, Send } from 'lucide-react';
import { useState } from 'react';
import { Link } from 'react-router';
import { Dialog } from '@/design/Dialog';
import { ErrorNotice } from '@/design/Page';
import { toast } from '@/design/toast';
import { fetchWrapUpPreview, sendWrapUp } from './api';
import { COUNT } from './model';
import { BUTTON, PRIMARY, Problem, Section, Select } from './ui';

/** From this year back to the first the server could have plays for. */
function yearChoices(now: number): number[] {
  const years: number[] = [];
  for (let year = now; year >= 2024; year -= 1) years.push(year);
  return years;
}

export function WrapUpAdmin() {
  const client = useQueryClient();
  const [now] = useState(() => new Date().getFullYear());
  const [year, setYear] = useState<number | 'all'>(now);
  const [target, setTarget] = useState('all');
  const [confirming, setConfirming] = useState(false);
  // The preview's list of recipients does not depend on the year.
  const preview = useQuery({
    queryKey: ['admin', 'wrap-up', 'recipients'],
    queryFn: ({ signal }) => fetchWrapUpPreview(now, 'me', signal),
  });
  const recipients = preview.data?.recipients ?? [];
  const count = target === 'all' ? recipients.length : 1;
  const send = useMutation({
    mutationFn: () => sendWrapUp(year, target),
    onSuccess: (sent) => {
      setConfirming(false);
      void client.invalidateQueries({ queryKey: ['admin', 'announcements'] });
      toast(`Đã gửi Wrap-Up tới ${COUNT.format(sent)} người`);
    },
  });
  const chosen = recipients.find((person) => person.id === target);
  const previewUser = chosen?.id ?? recipients[0]?.id;
  const previewLink = previewUser
    ? `/wrap-up?${new URLSearchParams({ user: previewUser, year: String(year) }).toString()}`
    : null;

  if (preview.isError) {
    return (
      <ErrorNotice
        title="Không tải được danh sách người nhận"
        error={preview.error}
        onRetry={() => void preview.refetch()}
      />
    );
  }

  return (
    <div className="grid gap-x-12 gap-y-10 xl:grid-cols-[minmax(0,28rem)_minmax(0,1fr)]">
      <Section title="Gửi Wrap-Up">
        <div className="space-y-4 rounded-3xl bg-wash p-5 sm:p-6">
          <Select
            label="Giai đoạn"
            value={String(year)}
            onChange={(event) =>
              setYear(event.target.value === 'all' ? 'all' : Number(event.target.value))
            }
          >
            {yearChoices(now).map((choice) => (
              <option key={choice} value={choice}>
                Năm {choice}
              </option>
            ))}
            <option value="all">Toàn hành trình</option>
          </Select>
          <Select
            label="Người nhận"
            value={target}
            onChange={(event) => setTarget(event.target.value)}
            disabled={preview.isPending}
          >
            <option value="all">Mọi tài khoản đã duyệt ({COUNT.format(recipients.length)})</option>
            {recipients.map((person) => (
              <option key={person.id} value={person.id}>
                {person.fullName || person.email} · {COUNT.format(person.totalPlays)} lượt
              </option>
            ))}
          </Select>
          <div className="flex flex-wrap gap-2 pt-2">
            {previewLink ? (
              <Link to={previewLink} className={BUTTON}>
                <Eye aria-hidden="true" className="size-4" />
                Xem trước{chosen ? '' : ` (${recipients[0]?.fullName ?? 'người đầu tiên'})`}
              </Link>
            ) : (
              <span className={`${BUTTON} opacity-50`} aria-disabled="true">
                <Eye aria-hidden="true" className="size-4" />
                Xem trước
              </span>
            )}
            <button
              type="button"
              disabled={preview.isPending || recipients.length === 0}
              onClick={() => setConfirming(true)}
              className={PRIMARY}
            >
              <Send aria-hidden="true" className="size-4" />
              Gửi
            </button>
          </div>
        </div>
      </Section>

      <Section title="Người nhận thấy gì">
        <div className="space-y-3 text-ink-2">
          <p>
            Mỗi người nhận một thông báo riêng tóm tắt giai đoạn đã chọn: số lượt nghe, thời gian
            nghe, bài và nghệ sĩ nghe nhiều nhất. Thông báo có nút mở Wrap-Up trong ứng dụng.
          </p>
          <p>
            Bản tóm tắt được tính từ lượt nghe máy chủ ghi nhận khi họ đã đăng nhập. Trang Wrap-Up
            trong ứng dụng tính từ lượt nghe trên thiết bị đang dùng, nên hai bên có thể chênh nhau.
          </p>
          <p>
            “Xem trước” mở Wrap-Up dựng từ số liệu của máy chủ cho người được chọn, đúng như khi
            gửi.
          </p>
        </div>
      </Section>

      <Dialog
        open={confirming}
        onClose={() => setConfirming(false)}
        dismissable={!send.isPending}
        title={`Gửi Wrap-Up tới ${COUNT.format(count)} người?`}
        description={`${year === 'all' ? 'Toàn hành trình' : `Năm ${year}`}. Mỗi người nhận một thông báo, không thu hồi hàng loạt được.`}
      >
        <Problem error={send.error} />
        <div className="flex flex-wrap justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={() => setConfirming(false)}
            disabled={send.isPending}
            className={BUTTON}
          >
            Huỷ
          </button>
          <button
            type="button"
            onClick={() => send.mutate()}
            disabled={send.isPending}
            className={PRIMARY}
          >
            {send.isPending ? 'Đang gửi…' : 'Gửi ngay'}
          </button>
        </div>
      </Dialog>
    </div>
  );
}
