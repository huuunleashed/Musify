import { describe, expect, it } from 'vitest';
import { statusMessage } from './api';

describe('statusMessage', () => {
  it('says the server is not ready for gateway errors', () => {
    for (const status of [502, 503, 504]) {
      expect(statusMessage(status)).toBe('Máy chủ chưa sẵn sàng. Thử lại sau giây lát.');
    }
  });

  it('tells a rate limit, a missing page and a crash apart', () => {
    expect(statusMessage(429)).toContain('nhanh');
    expect(statusMessage(404)).toContain('Không tìm thấy');
    expect(statusMessage(500)).toContain('sự cố');
  });

  it('never shows a bare status text', () => {
    expect(statusMessage(418)).toBe('Yêu cầu không thành công (mã 418).');
  });
});
