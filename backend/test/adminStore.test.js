import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const tempDir = mkdtempSync(join(tmpdir(), 'musify-admin-test-'));
process.env.ADMIN_DATA_DIR = tempDir;
delete process.env.SUPABASE_URL;
delete process.env.SUPABASE_SERVICE_ROLE_KEY;
delete process.env.ADMIN_PASSWORD;
process.env.ADMIN_USERNAME = 'owner';

const store = await import('../src/lib/adminStore.js');

test('Admin bootstrap, login, approval queue, user CRUD, password reset, and dashboard stats', async () => {
  try {
    // 1. First-run bootstrap needed when ADMIN_PASSWORD env is unset
    const statusBefore = store.getAdminBootstrapStatus();
    assert.equal(statusBefore.needsSetup, true);
    assert.equal('adminUsername' in statusBefore, false);

    // 2. Claim admin password once; second claim must reject with 409
    const claimed = store.bootstrapAdminPassword('owner', 'TestAdmin#2026');
    assert.ok(claimed.token);
    assert.equal(claimed.user.role, 'admin');
    assert.equal(store.getAdminBootstrapStatus().needsSetup, false);
    assert.throws(() => store.bootstrapAdminPassword('owner', 'OtherPass#2026'), {
      statusCode: 409,
    });

    // 3. Verify Admin login + token verification
    assert.equal(store.verifyAdminLogin('owner', 'wrong-pass'), null);
    const adminLogin = store.verifyAdminLogin('owner', 'TestAdmin#2026');
    assert.ok(adminLogin?.token);
    const verified = store.verifySessionToken(adminLogin.token);
    assert.equal(verified?.role, 'admin');

    // 4. Submit registration request -> pending user cannot log in yet
    const req = await store.submitRegistrationRequest({
      email: 'alice@example.com',
      fullName: 'Alice Nguyen',
      password: 'UserPass123',
      note: 'Bạn của Khôi',
    });
    assert.equal(req.status, 'pending');

    await assert.rejects(
      () => store.loginLocalUser({ email: 'alice@example.com', password: 'UserPass123' }),
      (err) => err.statusCode === 403 && err.code === 'PENDING_APPROVAL'
    );

    // 5. Approve request -> user can now log in
    await store.approveUserRequest(req.id);
    const userSession = await store.loginLocalUser({
      email: 'alice@example.com',
      password: 'UserPass123',
    });
    assert.equal(userSession.user.email, 'alice@example.com');

    // 6. Log plays -> dashboard & syncWithDatabase aggregate songs, hours, and lastPlayedAt
    store.recordLocalPlay({ userId: req.id, trackId: 'trk1', duration: 180 });
    store.recordLocalPlay({ userId: req.id, trackId: 'trk1', duration: 180 });
    store.recordLocalPlay({ userId: req.id, trackId: 'trk2', duration: 240 });
    const synced = await store.syncWithDatabase();
    assert.equal(synced.ok, true);
    assert.equal(synced.dashboard.summary.totalPlays, 3);
    assert.equal(synced.dashboard.summary.distinctSongs, 2);
    assert.ok(Math.abs(synced.dashboard.summary.totalHours - 600 / 3600) < 0.001);
    assert.ok(synced.users[0].lastPlayedAt);

    // 7. Edit user & reset password
    const edited = await store.updateManagedUser(req.id, {
      fullName: 'Alice Updated',
      role: 'admin',
      status: 'approved',
    });
    assert.equal(edited.fullName, 'Alice Updated');
    assert.equal(edited.role, 'admin');

    await store.resetManagedUserPassword(req.id, 'NewUserPass456');
    await assert.rejects(
      () => store.loginLocalUser({ email: 'alice@example.com', password: 'UserPass123' }),
      { statusCode: 401 }
    );
    const relogin = await store.loginLocalUser({
      email: 'alice@example.com',
      password: 'NewUserPass456',
    });
    assert.equal(relogin.user.role, 'admin');

    // 8. Admin creates a second user & deletes first user
    const created = await store.createManagedUser({
      email: 'bob@example.com',
      fullName: 'Bob Tran',
      password: 'BobPassword99',
      role: 'user',
    });
    assert.equal(created.status, 'approved');

    await store.deleteManagedUser(req.id);
    const remaining = await store.listAllUsersWithStats();
    assert.equal(remaining.length, 1);
    assert.equal(remaining[0].email, 'bob@example.com');
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});
