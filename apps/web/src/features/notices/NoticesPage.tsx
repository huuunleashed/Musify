import { Link } from 'react-router';
import { useAccount } from '@/account/store';
import { EmptyState, Page, PageTitle } from '@/design/Page';
import { NoticeList } from './NoticeList';

/** The bell's list as a page, for phones, where the nav has no room for a bell. */
export default function NoticesPage() {
  const status = useAccount((state) => state.status);
  return (
    <Page title="Thông báo">
      <PageTitle>Thông báo</PageTitle>
      {status === 'signed-in' ? (
        <div className="mt-8">
          <NoticeList columns />
        </div>
      ) : (
        <EmptyState
          title="Đăng nhập để nhận thông báo"
          hint="Thông báo từ quản trị viên được gửi tới tài khoản của bạn."
          action={
            <Link to="/account" className="font-semibold underline">
              Đến trang Tài khoản
            </Link>
          }
        />
      )}
    </Page>
  );
}
