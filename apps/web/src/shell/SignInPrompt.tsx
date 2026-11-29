import { LogIn } from 'lucide-react';
import { useNavigate } from 'react-router';
import { Dialog } from '@/design/Dialog';
import { useSignInPrompt } from '@/player/gate';
import { usePlayer } from '@/player/store';

/** Shown when someone signed out presses play on a server that keeps music for accounts. */
export function SignInPrompt() {
  const open = useSignInPrompt((state) => state.open);
  const hide = useSignInPrompt((state) => state.hide);
  const navigate = useNavigate();

  return (
    <Dialog
      open={open}
      onClose={hide}
      title="Đăng nhập để nghe nhạc"
      description="Bạn vẫn xem, tìm kiếm và lưu bài vào thư viện được. Để phát nhạc, hãy đăng nhập hoặc gửi yêu cầu tạo tài khoản."
    >
      <div className="flex flex-wrap justify-end gap-2">
        <button
          type="button"
          onClick={hide}
          className="min-h-11 rounded-full bg-wash px-5 text-sm font-semibold transition-colors hover:bg-wash-strong"
        >
          Để sau
        </button>
        <button
          type="button"
          onClick={() => {
            hide();
            usePlayer.getState().setExpanded(false);
            void navigate('/account');
          }}
          className="inline-flex min-h-11 items-center gap-2 rounded-full bg-ink px-5 text-sm font-semibold text-on-ink transition-opacity hover:opacity-90"
        >
          <LogIn aria-hidden="true" className="size-4" />
          Đăng nhập
        </button>
      </div>
    </Dialog>
  );
}
