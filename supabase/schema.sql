-- Supabase schema for Musify Music
-- Run this in the Supabase SQL Editor.

create extension if not exists pgcrypto;

create table if not exists public.profiles (
  id uuid primary key references auth.users(id) on delete cascade,
  full_name text,
  email text,
  role text not null default 'user',
  created_at timestamptz not null default now()
);

create table if not exists public.favorites (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  track_id text not null,
  title text,
  artist text,
  thumbnail text,
  duration integer,
  added_at timestamptz not null default now(),
  unique(user_id, track_id)
);

create table if not exists public.history (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  track_id text not null,
  title text,
  artist text,
  thumbnail text,
  duration integer,
  played_at timestamptz not null default now()
);
alter table public.history add column if not exists duration integer;

create table if not exists public.albums (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  name text not null,
  cover_url text,
  created_at timestamptz not null default now()
);
alter table public.albums add column if not exists cover_url text;

create table if not exists public.album_tracks (
  id uuid primary key default gen_random_uuid(),
  album_id uuid not null references public.albums(id) on delete cascade,
  user_id uuid not null references auth.users(id) on delete cascade,
  track_id text not null,
  title text,
  artist text,
  thumbnail text,
  added_at timestamptz not null default now(),
  unique(album_id, track_id)
);

create table if not exists public.downloads (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  track_id text not null,
  title text,
  artist text,
  thumbnail text,
  blob_url text,
  mime_type text,
  size_bytes bigint,
  downloaded_at timestamptz not null default now(),
  unique(user_id, track_id)
);

create table if not exists public.settings (
  user_id uuid primary key references auth.users(id) on delete cascade,
  shuffle boolean not null default false,
  repeat_mode text not null default 'off',
  current_track_id text,
  current_track jsonb,
  progress numeric not null default 0,
  ui_prefs jsonb,
  updated_at timestamptz not null default now()
);
alter table public.settings add column if not exists ui_prefs jsonb;

alter table public.profiles enable row level security;
alter table public.favorites enable row level security;
alter table public.history enable row level security;
alter table public.albums enable row level security;
alter table public.album_tracks enable row level security;
alter table public.downloads enable row level security;
alter table public.settings enable row level security;

drop policy if exists "Users can view own profile" on public.profiles;
create policy "Users can view own profile"
  on public.profiles for select
  using (auth.uid() = id);

drop policy if exists "Users can update own profile" on public.profiles;
create policy "Users can update own profile"
  on public.profiles for update
  using (auth.uid() = id);

drop policy if exists "Users can insert own profile" on public.profiles;
create policy "Users can insert own profile"
  on public.profiles for insert
  with check (auth.uid() = id);

drop policy if exists "Users can manage own favorites" on public.favorites;
create policy "Users can manage own favorites"
  on public.favorites for all
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

drop policy if exists "Users can manage own history" on public.history;
create policy "Users can manage own history"
  on public.history for all
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

drop policy if exists "Users can manage own albums" on public.albums;
create policy "Users can manage own albums"
  on public.albums for all
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

drop policy if exists "Users can manage own album tracks" on public.album_tracks;
create policy "Users can manage own album tracks"
  on public.album_tracks for all
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

drop policy if exists "Users can manage own downloads" on public.downloads;
create policy "Users can manage own downloads"
  on public.downloads for all
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

drop policy if exists "Users can manage own settings" on public.settings;
create policy "Users can manage own settings"
  on public.settings for all
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

-- ------------------------- Admin listening dashboard -------------------------
-- security definer so it can read profiles.role for the *current* caller
-- without recursing into the RLS policy that itself reads profiles.
create or replace function public.is_admin()
returns boolean
language sql
security definer
set search_path = public
stable
as $$
  select exists (
    select 1 from public.profiles
    where id = auth.uid() and role = 'admin'
  );
$$;

drop policy if exists "Admins can view all profiles" on public.profiles;
create policy "Admins can view all profiles"
  on public.profiles for select
  using (public.is_admin());

drop policy if exists "Admins can view all history" on public.history;
create policy "Admins can view all history"
  on public.history for select
  using (public.is_admin());

-- Per-user listening summary (song count, distinct songs, total hours).
-- Returns an empty set for non-admins — the RLS-gated is_admin() check is
-- the real guard; the frontend also hides the dashboard from non-admins.
create or replace function public.admin_listening_stats()
returns table (
  user_id uuid,
  email text,
  full_name text,
  total_plays bigint,
  distinct_songs bigint,
  total_seconds numeric
)
language sql
security definer
set search_path = public
stable
as $$
  select
    p.id as user_id,
    p.email,
    p.full_name,
    count(h.id) as total_plays,
    count(distinct h.track_id) as distinct_songs,
    coalesce(sum(h.duration), 0) as total_seconds
  from public.profiles p
  left join public.history h on h.user_id = p.id
  where public.is_admin()
  group by p.id, p.email, p.full_name
  order by total_plays desc;
$$;

grant execute on function public.admin_listening_stats() to authenticated;
grant execute on function public.is_admin() to authenticated;

-- ---------------------------- Auto-create profile ----------------------------
-- The app only writes to public.profiles when the user edits their name on
-- the Account page — a fresh signup otherwise leaves no row there. This
-- trigger inserts one automatically for every new auth.users row, regardless
-- of signup method (email/password, email confirmation on or off, etc.).
create or replace function public.handle_new_user()
returns trigger
language plpgsql
security definer
set search_path = public
as $$
begin
  insert into public.profiles (id, email, full_name, role)
  values (
    new.id,
    new.email,
    coalesce(new.raw_user_meta_data->>'full_name', new.email, ''),
    'user'
  )
  on conflict (id) do nothing;
  return new;
end;
$$;

drop trigger if exists on_auth_user_created on auth.users;
create trigger on_auth_user_created
  after insert on auth.users
  for each row execute function public.handle_new_user();

-- Backfill: create profiles for any existing auth.users that don't have one
-- yet (accounts created before this trigger existed).
insert into public.profiles (id, email, full_name, role)
select u.id, u.email, coalesce(u.raw_user_meta_data->>'full_name', u.email, ''), 'user'
from auth.users u
left join public.profiles p on p.id = u.id
where p.id is null;

-- Backfill: fill in full_name with the email for existing profiles that were
-- created blank (before this default existed).
update public.profiles
set full_name = email
where (full_name is null or full_name = '') and email is not null;

-- ---------------------- Admin Announcements & Read Receipts ----------------------
create table if not exists public.admin_announcements (
  id uuid primary key default gen_random_uuid(),
  title text not null,
  message text not null,
  level text not null default 'info' check (level in ('info', 'update', 'warning', 'urgent')),
  target_user_id uuid references auth.users(id) on delete cascade,
  is_active boolean not null default true,
  created_by text,
  created_at timestamptz not null default now()
);

create index if not exists idx_admin_announcements_active_created
  on public.admin_announcements (is_active, created_at desc);

create table if not exists public.announcement_reads (
  id uuid primary key default gen_random_uuid(),
  announcement_id uuid not null references public.admin_announcements(id) on delete cascade,
  user_id uuid not null references auth.users(id) on delete cascade,
  read_at timestamptz not null default now(),
  unique(announcement_id, user_id)
);

create index if not exists idx_announcement_reads_user
  on public.announcement_reads (user_id, announcement_id);

alter table public.admin_announcements enable row level security;
alter table public.announcement_reads enable row level security;

drop policy if exists "Users can view active targeted announcements" on public.admin_announcements;
create policy "Users can view active targeted announcements"
  on public.admin_announcements for select
  using (
    is_active = true
    and (target_user_id is null or target_user_id = auth.uid())
  );

drop policy if exists "Admins can manage all announcements" on public.admin_announcements;
create policy "Admins can manage all announcements"
  on public.admin_announcements for all
  using (public.is_admin())
  with check (public.is_admin());

drop policy if exists "Users can view own announcement reads" on public.announcement_reads;
create policy "Users can view own announcement reads"
  on public.announcement_reads for select
  using (auth.uid() = user_id);

drop policy if exists "Users can mark own announcements as read" on public.announcement_reads;
create policy "Users can mark own announcements as read"
  on public.announcement_reads for insert
  with check (auth.uid() = user_id);

drop policy if exists "Admins can view all announcement reads" on public.announcement_reads;
create policy "Admins can view all announcement reads"
  on public.announcement_reads for select
  using (public.is_admin());

