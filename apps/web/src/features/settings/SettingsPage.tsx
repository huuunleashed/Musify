import { Download, FlaskConical, MonitorDown, Trash2, Upload, UserRound } from 'lucide-react';
import { useRef, type ChangeEvent, type ReactNode } from 'react';
import { Link } from 'react-router';
import { displayName } from '@/account/model';
import { useAccount } from '@/account/store';
import { useInstall } from '@/app/install';
import { Page, PageTitle } from '@/design/Page';
import { Range } from '@/design/Range';
import { Segmented } from '@/design/Segmented';
import { toast } from '@/design/toast';
import { updateGlassSettings, useGlassMode, useGlassSettings } from '@/glass';
import { useLibrary } from '@/library/store';
import { appleTouch } from '@/lib/device';
import { exportLibrary, importSummary, parseLibraryFile } from '@/library/transfer';
import { EqualizerButton } from '@/player/EqualizerPanel';
import { SleepTimerPanel } from '@/player/SleepButton';
import { usePlayer } from '@/player/store';
import { Appearance } from './Appearance';

const GLASS_NOTE = {
  refract: 'Đang khúc xạ hình nền qua viền kính.',
  frost: 'Trình duyệt này không hỗ trợ khúc xạ nền; kính hiển thị dạng mờ.',
  solid: 'Hiệu ứng trong suốt đang tắt.',
} as const;

const SHORTCUTS: [string, string][] = [
  ['Space hoặc K', 'Phát / tạm dừng'],
  ['← →', 'Tua 5 giây'],
  ['Shift + ← →', 'Bài trước / bài tiếp'],
  ['↑ ↓', 'Âm lượng'],
  ['M', 'Tắt / bật tiếng'],
  ['/', 'Tìm kiếm'],
  ['T', 'Chế độ thư giãn'],
  ['Esc', 'Đóng trình phát, thoát Chế độ thư giãn'],
];

const ACTION =
  'inline-flex items-center gap-2 rounded-full bg-wash px-5 py-2.5 text-sm font-semibold transition-colors hover:bg-wash-strong';

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="min-w-0">
      <h2 className="font-display text-2xl font-bold">{title}</h2>
      <div className="mt-5 space-y-6">{children}</div>
    </section>
  );
}

/** The glass material: how see-through it is and whether it bends what is behind it. */
function GlassMaterial() {
  const glass = useGlassSettings();
  const glassMode = useGlassMode();

  return (
    <Section title="Kính">
      <Segmented
        label="Độ trong suốt"
        value={glass.transparency}
        options={[
          { value: 'system', label: 'Theo hệ thống' },
          { value: 'on', label: 'Bật' },
          { value: 'off', label: 'Tắt' },
        ]}
        onChange={(transparency) => updateGlassSettings({ transparency })}
      />
      <Range
        label="Độ trong của kính"
        ends={['Đục', 'Trong']}
        value={glass.clarity}
        disabled={glassMode === 'solid'}
        onChange={(clarity) => updateGlassSettings({ clarity })}
      />
      <div>
        <Segmented
          label="Thấu kính"
          value={glass.refraction ? 'on' : 'off'}
          options={[
            { value: 'on', label: 'Khúc xạ' },
            { value: 'off', label: 'Kính mờ' },
          ]}
          onChange={(value) => updateGlassSettings({ refraction: value === 'on' })}
        />
        <p className="mt-2 text-xs text-ink-3">{GLASS_NOTE[glassMode]}</p>
      </div>
    </Section>
  );
}

function Playback() {
  const normalize = usePlayer((state) => state.normalize);
  const setNormalize = usePlayer((state) => state.setNormalize);
  const autoplay = usePlayer((state) => state.autoplay);
  const setAutoplay = usePlayer((state) => state.setAutoplay);

  return (
    <Section title="Phát nhạc">
      <div className="max-md:[&_button]:min-h-11">
        <Segmented
          label="Âm lượng cân bằng"
          value={normalize ? 'on' : 'off'}
          options={[
            { value: 'on', label: 'Bật' },
            { value: 'off', label: 'Tắt' },
          ]}
          onChange={(value) => setNormalize(value === 'on')}
        />
        <p className="mt-2 text-xs text-ink-2">
          Giảm âm lượng những bài quá lớn để các bài nghe đều hơn. Lần đầu nghe có thể mất vài giây.
          {appleTouch &&
            ' Trên iPhone và iPad, tính năng này có thể làm nhạc dừng khi khóa màn hình. Để nghe nền, hãy tắt tính năng này và bộ chỉnh âm rồi mở lại Musify.'}
        </p>
      </div>
      <div>
        <h3 className="text-xs text-ink-2">Âm thanh</h3>
        <div className="mt-2">
          <EqualizerButton variant="button" />
        </div>
      </div>
      <div>
        <Segmented
          label="Khi hết hàng chờ"
          value={autoplay ? 'on' : 'off'}
          options={[
            { value: 'on', label: 'Phát tiếp bài tương tự' },
            { value: 'off', label: 'Dừng lại' },
          ]}
          onChange={(value) => setAutoplay(value === 'on')}
        />
      </div>
      <div>
        <h3 className="text-xs text-ink-2">Hẹn giờ tắt</h3>
        <div className="mt-2 max-w-xs">
          <SleepTimerPanel />
        </div>
      </div>
    </Section>
  );
}

function LibraryData() {
  const importData = useLibrary((state) => state.importData);
  const clearHistory = useLibrary((state) => state.clearHistory);
  const file = useRef<HTMLInputElement>(null);

  const download = () => {
    const { favorites, history, playlists, recentSearches } = useLibrary.getState();
    const now = Date.now();
    const blob = new Blob([exportLibrary({ favorites, history, playlists, recentSearches }, now)], {
      type: 'application/json',
    });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `musify-thu-vien-${new Date(now).toISOString().slice(0, 10)}.json`;
    link.click();
    URL.revokeObjectURL(url);
    toast('Đã xuất thư viện');
  };

  const upload = async (event: ChangeEvent<HTMLInputElement>) => {
    const [chosen] = event.target.files ?? [];
    event.target.value = ''; // let the same file be chosen again
    if (!chosen) return;
    const incoming = parseLibraryFile(await chosen.text());
    if (!incoming) {
      toast('Tệp này không phải bản xuất thư viện Musify');
      return;
    }
    const before = useLibrary.getState();
    importData(incoming);
    toast(importSummary(before, useLibrary.getState()));
  };

  return (
    <Section title="Thư viện">
      <p className="text-sm text-ink-2">
        Thư viện được lưu trên thiết bị này. Xuất ra tệp để sao lưu hoặc chuyển sang thiết bị khác;
        khi nhập, dữ liệu được gộp vào chứ không ghi đè.
      </p>
      <div className="flex flex-wrap gap-3">
        <button type="button" onClick={download} className={ACTION}>
          <Download aria-hidden="true" className="size-4" />
          Xuất thư viện
        </button>
        <button type="button" onClick={() => file.current?.click()} className={ACTION}>
          <Upload aria-hidden="true" className="size-4" />
          Nhập thư viện
        </button>
        <input
          ref={file}
          type="file"
          accept="application/json,.json"
          onChange={(event) => void upload(event)}
          className="sr-only"
          aria-label="Chọn tệp thư viện để nhập"
          tabIndex={-1}
        />
        <button
          type="button"
          onClick={() => {
            clearHistory();
            toast('Đã xóa lịch sử nghe');
          }}
          className={ACTION}
        >
          <Trash2 aria-hidden="true" className="size-4" />
          Xóa lịch sử nghe
        </button>
      </div>
    </Section>
  );
}

function AppInfo() {
  const user = useAccount((state) => state.user);
  const available = useInstall((state) => state.available);
  const installed = useInstall((state) => state.installed);
  const install = useInstall((state) => state.install);

  return (
    <Section title="Ứng dụng">
      <div className="flex flex-wrap gap-3">
        <Link to="/account" className={ACTION}>
          <UserRound aria-hidden="true" className="size-4" />
          {user ? displayName(user) : 'Đăng nhập hoặc đăng ký'}
        </Link>
        {available && (
          <button
            type="button"
            onClick={() =>
              void install().then((accepted) => {
                if (accepted) toast('Đã cài Musify');
              })
            }
            className={ACTION}
          >
            <MonitorDown aria-hidden="true" className="size-4" />
            Cài Musify thành ứng dụng
          </button>
        )}
        <Link to="/lab/glass" className={ACTION}>
          <FlaskConical aria-hidden="true" className="size-4" />
          Glass Lab
        </Link>
      </div>
      {installed ? (
        <p className="text-sm text-ink-2">Musify đang chạy như một ứng dụng đã cài.</p>
      ) : (
        !available && (
          <p className="text-sm text-ink-2">
            Để cài: mở menu của trình duyệt và chọn “Cài đặt ứng dụng” hoặc “Thêm vào Màn hình
            chính”.
          </p>
        )
      )}

      <div>
        <h3 className="text-xs text-ink-2">Phím tắt</h3>
        <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-sm">
          {SHORTCUTS.map(([keys, action]) => (
            <div key={keys} className="contents">
              <dt>
                <kbd className="tabular rounded-md bg-wash px-2 py-0.5 font-sans text-ink">
                  {keys}
                </kbd>
              </dt>
              <dd className="text-ink-2">{action}</dd>
            </div>
          ))}
        </dl>
      </div>
    </Section>
  );
}

export default function SettingsPage() {
  return (
    <Page title="Cài đặt">
      <PageTitle>Cài đặt</PageTitle>
      <div className="panel-grid mt-12">
        <Appearance />
        <GlassMaterial />
        <Playback />
        <LibraryData />
        <AppInfo />
      </div>
    </Page>
  );
}
