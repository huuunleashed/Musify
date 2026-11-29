import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useServerOptions } from '@/account/serverOptions';
import { Switch } from '@/design/Switch';
import { toast } from '@/design/toast';
import { AlertTriangle, CheckCircle2, OctagonAlert } from 'lucide-react';
import { ErrorNotice } from '@/design/Page';
import {
  fetchAudio,
  fetchHealth,
  fetchSettings,
  saveSettings,
  type Health,
  type HealthPoint,
} from './api';
import { COUNT, formatBytes, formatUptime, formatWhen } from './model';
import { Figure, Meter, Section } from './ui';

const HEALTH_EVERY_MS = 10_000;
const AUDIO_EVERY_MS = 15_000;

const STATUS = {
  healthy: { label: 'Ổn định', icon: CheckCircle2, tone: 'text-accent' },
  warning: { label: 'Cần để ý', icon: AlertTriangle, tone: 'text-warn' },
  critical: { label: 'Quá tải', icon: OctagonAlert, tone: 'text-danger' },
} as const;

/** The last five minutes of one figure, as a line. The latest value is written beside it. */
function Trace({
  points,
  pick,
  label,
}: {
  points: HealthPoint[];
  pick: (point: HealthPoint) => number;
  label: string;
}) {
  if (points.length < 2) return null;
  const width = 240;
  const height = 48;
  const step = width / (points.length - 1);
  const line = points
    .map(
      (point, index) =>
        `${(index * step).toFixed(1)},${(height - (pick(point) / 100) * height).toFixed(1)}`,
    )
    .join(' ');
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      className="mt-3 h-12 w-full text-accent"
    >
      <polyline
        points={`0,${height} ${line} ${width},${height}`}
        fill="currentColor"
        opacity="0.12"
      />
      <polyline
        points={line}
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        vectorEffect="non-scaling-stroke"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function Machine({ health }: { health: Health }) {
  const status = STATUS[health.status];
  const Icon = status.icon;
  return (
    <Section title="Máy chủ">
      <div className="flex flex-wrap items-center gap-3">
        <Icon aria-hidden="true" className={`size-6 ${status.tone}`} />
        <p className="font-semibold">{status.label}</p>
        <p className="text-sm text-ink-3">Đo lúc {formatWhen(health.collectedAt)}</p>
      </div>
      {health.warnings.length > 0 && (
        <ul className="mt-3 space-y-1 text-sm text-warn">
          {health.warnings.map((warning) => (
            <li key={warning}>{warning}</li>
          ))}
        </ul>
      )}
      <dl className="mt-8 grid gap-x-10 gap-y-10 sm:grid-cols-2 2xl:grid-cols-4">
        <div>
          <Figure
            label="CPU"
            value={`${Math.round(health.cpu.usagePercent)}%`}
            detail={`${health.cpu.cores} nhân · ${health.cpu.model || 'không rõ loại'}`}
          />
          <Trace
            points={health.history}
            pick={(point) => point.cpuPercent}
            label="CPU trong năm phút qua"
          />
        </div>
        <div>
          <Figure
            label="Bộ nhớ"
            value={`${Math.round(health.memory.usedPercent)}%`}
            detail={`${formatBytes(health.memory.usedBytes)} / ${formatBytes(health.memory.totalBytes)}`}
          />
          <Trace
            points={health.history}
            pick={(point) => point.ramPercent}
            label="Bộ nhớ trong năm phút qua"
          />
        </div>
        {health.disks.map((disk) => (
          <div key={disk.mount}>
            <Figure
              label="Ổ đĩa"
              value={`${Math.round(disk.usedPercent)}%`}
              detail={`${formatBytes(disk.usedBytes)} / ${formatBytes(disk.totalBytes)}`}
            />
            <div className="mt-3">
              <Meter
                percent={disk.usedPercent}
                tone={disk.usedPercent >= 85 ? 'bg-warn' : 'bg-accent'}
              />
            </div>
            <p className="mt-2 truncate text-xs text-ink-3" title={disk.mount}>
              {disk.mount}
            </p>
          </div>
        ))}
        <Figure
          label="Đã chạy"
          value={formatUptime(health.process.uptimeSec)}
          detail={`Máy bật ${formatUptime(health.host.uptimeSec)} · ${health.host.runtime}`}
        />
        {health.temperatureC !== null && (
          <Figure label="Nhiệt độ" value={`${Math.round(health.temperatureC)}°C`} />
        )}
        <Figure
          label="Bộ nhớ tiến trình"
          value={formatBytes(health.process.rssBytes)}
          detail={`Trễ hẹn giờ ${Math.round(health.process.schedulerLagMs)} ms`}
        />
        {health.rooms && (
          <Figure
            label="Phòng nghe chung"
            value={COUNT.format(health.rooms.totalRooms)}
            detail={`${COUNT.format(health.rooms.publicRooms)} công khai · ${COUNT.format(health.rooms.totalListeners)} người đang nghe`}
          />
        )}
      </dl>
    </Section>
  );
}

function Audio() {
  const audio = useQuery({
    queryKey: ['admin', 'audio'],
    queryFn: ({ signal }) => fetchAudio(signal),
    refetchInterval: AUDIO_EVERY_MS,
  });
  if (audio.isPending) {
    return <div aria-hidden="true" className="h-40 animate-pulse rounded-3xl bg-wash" />;
  }
  if (audio.isError) {
    return (
      <ErrorNotice
        title="Không đọc được số liệu âm thanh"
        error={audio.error}
        onRetry={() => void audio.refetch()}
      />
    );
  }
  const data = audio.data;
  const share = data.maxBytes > 0 ? (data.bytes / data.maxBytes) * 100 : 0;
  return (
    <Section title="Âm thanh">
      <dl className="grid gap-x-10 gap-y-10 sm:grid-cols-2 2xl:grid-cols-4">
        <div>
          <Figure
            label="Bộ đệm trên đĩa"
            value={formatBytes(data.bytes)}
            detail={`${COUNT.format(data.tracks)} bài · giới hạn ${formatBytes(data.maxBytes)}`}
          />
          <div className="mt-3">
            <Meter percent={share} />
          </div>
        </div>
        <Figure
          label="Đang tải"
          value={COUNT.format(data.downloading)}
          detail="Bài đang được lấy từ YouTube"
        />
        <Figure
          label="yt-dlp"
          value={data.ytDlp.found ? (data.ytDlp.version ?? 'Có') : 'Chưa cài'}
          detail={
            data.ytDlp.found
              ? (data.ytDlp.path ?? '')
              : 'Thiếu nó, đa số bài chỉ phát được phút đầu.'
          }
        />
        <Figure
          label="Đã chạy"
          value={formatUptime(data.uptimeSeconds)}
          detail={<span className="[overflow-wrap:anywhere]">Dữ liệu ở {data.dataDir}</span>}
        />
      </dl>
    </Section>
  );
}

/** Switches that change how the server treats everyone. */
function Rules() {
  const client = useQueryClient();
  const settings = useQuery({
    queryKey: ['admin', 'settings'],
    queryFn: ({ signal }) => fetchSettings(signal),
  });
  const save = useMutation({
    mutationFn: saveSettings,
    onSuccess: (saved) => {
      client.setQueryData(['admin', 'settings'], saved);
      useServerOptions.setState({ listenRequiresAccount: saved.listenRequiresAccount });
      toast(
        saved.listenRequiresAccount
          ? 'Từ giờ cần đăng nhập để nghe nhạc'
          : 'Ai cũng nghe được, không cần đăng nhập',
      );
    },
    onError: () => toast('Không lưu được thay đổi'),
  });
  return (
    <Section title="Quy định">
      {settings.isPending ? (
        <div aria-hidden="true" className="h-14 animate-pulse rounded-2xl bg-wash" />
      ) : settings.isError ? (
        <ErrorNotice
          title="Không đọc được quy định"
          error={settings.error}
          onRetry={() => void settings.refetch()}
        />
      ) : (
        <div className="max-w-xl">
          <Switch
            label="Cần đăng nhập để nghe nhạc"
            hint="Khách vẫn xem và tìm được nhạc, nhưng phải đăng nhập mới phát được. Máy chủ kiểm tra từng lần phát."
            checked={save.variables?.listenRequiresAccount ?? settings.data.listenRequiresAccount}
            onChange={(checked) => save.mutate({ listenRequiresAccount: checked })}
          />
        </div>
      )}
    </Section>
  );
}

export function Server() {
  const health = useQuery({
    queryKey: ['admin', 'health'],
    queryFn: ({ signal }) => fetchHealth(signal),
    refetchInterval: HEALTH_EVERY_MS,
  });
  return (
    <div className="space-y-16">
      <Rules />
      <Audio />
      {health.isPending ? (
        <div aria-hidden="true" className="h-64 animate-pulse rounded-3xl bg-wash" />
      ) : health.isError ? (
        <ErrorNotice
          title="Không đọc được tình trạng máy chủ"
          error={health.error}
          onRetry={() => void health.refetch()}
        />
      ) : (
        <Machine health={health.data} />
      )}
    </div>
  );
}
