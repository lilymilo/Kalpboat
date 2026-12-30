-- KALPBOAT - skema database Supabase (PostgreSQL)
-- Jalankan di Dashboard Supabase > SQL Editor SEBELUM seed.sql. Aman dijalankan ulang.

-- ===== TABEL =====

-- Profil user, 1:1 dengan auth.users
create table if not exists public.profiles (
  id uuid primary key references auth.users(id) on delete cascade,
  full_name text,
  role text not null default 'researcher' check (role in ('researcher','mentor','admin')),
  avatar_url text,
  created_at timestamptz not null default now()
);

-- Chronicle = proyek riset
create table if not exists public.chronicles (
  id uuid primary key default gen_random_uuid(),
  owner_id uuid not null references public.profiles(id) on delete cascade,
  title text not null check (char_length(title) between 1 and 200),
  description text,
  subject text not null check (subject in ('fisika','matematika','kimia')),
  license text not null default 'CC-BY 4.0'
    check (license in ('CC-BY 4.0','CC-BY-NC','MIT','Apache-2.0','Restricted')),
  is_public boolean not null default false,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

-- Branch = cabang/salinan proyek (fork). Prime line = cabang utama.
create table if not exists public.branches (
  id uuid primary key default gen_random_uuid(),
  chronicle_id uuid not null references public.chronicles(id) on delete cascade,
  parent_branch_id uuid references public.branches(id) on delete set null,
  author_id uuid not null references public.profiles(id) on delete cascade,
  name text not null check (char_length(name) between 1 and 100),
  is_prime_line boolean not null default false,
  created_at timestamptz not null default now(),
  unique (chronicle_id, name)
);
create unique index if not exists branches_one_prime on public.branches(chronicle_id) where is_prime_line;

-- Anchor = versi permanen + hash SHA-256. Tidak bisa diubah (tidak ada policy update).
create table if not exists public.anchors (
  id uuid primary key default gen_random_uuid(),
  branch_id uuid not null references public.branches(id) on delete cascade,
  author_id uuid not null references public.profiles(id) on delete cascade,
  message text not null,
  scene_json jsonb not null,
  status_label text not null default 'Illustrative (AI-Assisted Draft)'
    check (status_label in ('Illustrative (AI-Assisted Draft)','Data-Bound & Verified')),
  sha256_hash text not null check (sha256_hash ~ '^[0-9a-f]{64}$'),
  created_at timestamptz not null default now()
);
create index if not exists anchors_branch_time on public.anchors(branch_id, created_at desc);

-- Katalog resmi balok 3D (AI hanya boleh memakai slug dari sini)
create table if not exists public.components (
  id uuid primary key default gen_random_uuid(),
  slug text not null unique,
  name text not null,
  category text not null check (category in ('fisika','matematika','kimia','umum')),
  geometry_type text not null,
  default_params jsonb not null default '{}'::jsonb,
  description text
);

-- Katalog bahan, termasuk material lokal Indonesia
create table if not exists public.materials (
  id uuid primary key default gen_random_uuid(),
  slug text not null unique,
  name text not null,
  is_local_indonesia boolean not null default false,
  properties jsonb not null default '{}'::jsonb,
  color_hex text not null check (color_hex ~ '^#[0-9A-Fa-f]{6}$')
);

-- Codex = kamus istilah sulit per chronicle
create table if not exists public.codex_entries (
  id uuid primary key default gen_random_uuid(),
  chronicle_id uuid not null references public.chronicles(id) on delete cascade,
  term text not null,
  simple_explanation text not null,
  created_at timestamptz not null default now()
);

-- Catatan file yang diunggah
create table if not exists public.uploads (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles(id) on delete cascade,
  chronicle_id uuid references public.chronicles(id) on delete set null,
  file_name text not null,
  file_type text not null check (file_type in ('pdf','csv')),
  file_size_bytes integer not null check (file_size_bytes between 1 and 5242880),
  storage_path text not null,
  extracted_text text,
  created_at timestamptz not null default now()
);

-- Log pemakaian AI (untuk kuota 10x/hari)
create table if not exists public.ai_usage_logs (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles(id) on delete cascade,
  prompt_tokens integer not null default 0,
  status text not null check (status in ('pending','success','fallback','rejected','error')),
  created_at timestamptz not null default now()
);
create index if not exists ai_usage_user_time on public.ai_usage_logs(user_id, created_at);

-- ===== FUNGSI & TRIGGER =====

-- Buat profil otomatis saat user daftar. Role TIDAK diambil dari metadata (cegah user mengangkat diri jadi admin).
create or replace function public.handle_new_user() returns trigger
language plpgsql security definer set search_path = public as $$
begin
  insert into public.profiles (id, full_name, avatar_url)
  values (new.id, new.raw_user_meta_data->>'full_name', new.raw_user_meta_data->>'avatar_url')
  on conflict (id) do nothing;
  return new;
end $$;
drop trigger if exists on_auth_user_created on auth.users;
create trigger on_auth_user_created after insert on auth.users
  for each row execute function public.handle_new_user();

-- Setiap chronicle baru otomatis punya branch "main" (prime line)
create or replace function public.handle_new_chronicle() returns trigger
language plpgsql security definer set search_path = public as $$
begin
  insert into public.branches (chronicle_id, author_id, name, is_prime_line)
  values (new.id, new.owner_id, 'main', true);
  return new;
end $$;
drop trigger if exists on_chronicle_created on public.chronicles;
create trigger on_chronicle_created after insert on public.chronicles
  for each row execute function public.handle_new_chronicle();

create or replace function public.touch_updated_at() returns trigger
language plpgsql as $$ begin new.updated_at = now(); return new; end $$;
drop trigger if exists chronicles_touch on public.chronicles;
create trigger chronicles_touch before update on public.chronicles
  for each row execute function public.touch_updated_at();

-- Helper RLS (security definer agar policy tidak saling memanggil tanpa henti)
create or replace function public.is_chronicle_owner(cid uuid) returns boolean
language sql stable security definer set search_path = public as $$
  select exists(select 1 from chronicles where id = cid and owner_id = auth.uid()) $$;
create or replace function public.can_read_chronicle(cid uuid) returns boolean
language sql stable security definer set search_path = public as $$
  select exists(select 1 from chronicles where id = cid and (is_public or owner_id = auth.uid())) $$;

-- Ambil jatah AI secara atomik (dipakai backend saja). Return id log, atau NULL kalau kuota habis.
-- Hari dihitung memakai zona waktu Asia/Jakarta.
create or replace function public.consume_ai_quota(p_user uuid, p_limit int) returns uuid
language plpgsql security definer set search_path = public as $$
declare used int; new_id uuid;
begin
  perform pg_advisory_xact_lock(hashtext(p_user::text));
  select count(*) into used from ai_usage_logs
   where user_id = p_user
     and created_at >= (date_trunc('day', now() at time zone 'Asia/Jakarta') at time zone 'Asia/Jakarta');
  if used >= p_limit then return null; end if;
  insert into ai_usage_logs (user_id, status) values (p_user, 'pending') returning id into new_id;
  return new_id;
end $$;
revoke execute on function public.consume_ai_quota(uuid,int) from public, anon, authenticated;
grant execute on function public.consume_ai_quota(uuid,int) to service_role;

-- ===== HAK AKSES DASAR + RLS =====

grant usage on schema public to anon, authenticated, service_role;
grant all on all tables in schema public to service_role;
revoke all on public.profiles, public.chronicles, public.branches, public.anchors, public.components,
  public.materials, public.codex_entries, public.uploads, public.ai_usage_logs from anon, authenticated;
grant select on public.profiles, public.chronicles, public.branches, public.anchors,
  public.components, public.materials, public.codex_entries to anon, authenticated;
grant update (full_name, avatar_url) on public.profiles to authenticated; -- role tidak bisa diubah user
grant insert, update, delete on public.chronicles, public.codex_entries to authenticated;
grant insert, update, delete on public.branches to authenticated;
grant select on public.uploads, public.ai_usage_logs to authenticated;
-- anchors, uploads, ai_usage_logs hanya ditulis backend (service_role) supaya hash & kuota tidak bisa dipalsukan.

alter table public.profiles enable row level security;
alter table public.chronicles enable row level security;
alter table public.branches enable row level security;
alter table public.anchors enable row level security;
alter table public.components enable row level security;
alter table public.materials enable row level security;
alter table public.codex_entries enable row level security;
alter table public.uploads enable row level security;
alter table public.ai_usage_logs enable row level security;

drop policy if exists profiles_read on public.profiles;
create policy profiles_read on public.profiles for select using (true);
drop policy if exists profiles_update on public.profiles;
create policy profiles_update on public.profiles for update using (id = auth.uid()) with check (id = auth.uid());

drop policy if exists chronicles_read on public.chronicles;
create policy chronicles_read on public.chronicles for select using (is_public or owner_id = auth.uid());
drop policy if exists chronicles_insert on public.chronicles;
create policy chronicles_insert on public.chronicles for insert with check (owner_id = auth.uid());
drop policy if exists chronicles_update on public.chronicles;
create policy chronicles_update on public.chronicles for update using (owner_id = auth.uid()) with check (owner_id = auth.uid());
drop policy if exists chronicles_delete on public.chronicles;
create policy chronicles_delete on public.chronicles for delete using (owner_id = auth.uid());

-- Fork di chronicle orang lain hanya dibuat lewat backend (cek lisensi di sana)
drop policy if exists branches_read on public.branches;
create policy branches_read on public.branches for select using (public.can_read_chronicle(chronicle_id));
drop policy if exists branches_insert on public.branches;
create policy branches_insert on public.branches for insert with check (
  author_id = auth.uid() and public.is_chronicle_owner(chronicle_id) and not is_prime_line);
drop policy if exists branches_update on public.branches;
create policy branches_update on public.branches for update
  using (public.is_chronicle_owner(chronicle_id)) with check (public.is_chronicle_owner(chronicle_id));
drop policy if exists branches_delete on public.branches;
create policy branches_delete on public.branches for delete
  using (public.is_chronicle_owner(chronicle_id) and not is_prime_line);

drop policy if exists anchors_read on public.anchors;
create policy anchors_read on public.anchors for select using (
  exists(select 1 from public.branches b where b.id = branch_id and public.can_read_chronicle(b.chronicle_id)));

drop policy if exists components_read on public.components;
create policy components_read on public.components for select using (true);
drop policy if exists materials_read on public.materials;
create policy materials_read on public.materials for select using (true);

drop policy if exists codex_read on public.codex_entries;
create policy codex_read on public.codex_entries for select using (public.can_read_chronicle(chronicle_id));
drop policy if exists codex_write on public.codex_entries;
create policy codex_write on public.codex_entries for all
  using (public.is_chronicle_owner(chronicle_id)) with check (public.is_chronicle_owner(chronicle_id));

drop policy if exists uploads_read on public.uploads;
create policy uploads_read on public.uploads for select using (user_id = auth.uid());
drop policy if exists ai_usage_read on public.ai_usage_logs;
create policy ai_usage_read on public.ai_usage_logs for select using (user_id = auth.uid());

-- ===== STORAGE =====
-- Bucket private, maks 5MB, hanya PDF/CSV. Path file: <user_id>/<nama_file>
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('research-uploads','research-uploads', false, 5242880,
        array['application/pdf','text/csv','application/vnd.ms-excel'])
on conflict (id) do update set public = excluded.public,
  file_size_limit = excluded.file_size_limit, allowed_mime_types = excluded.allowed_mime_types;

drop policy if exists research_uploads_read_own on storage.objects;
create policy research_uploads_read_own on storage.objects for select to authenticated
  using (bucket_id = 'research-uploads' and (storage.foldername(name))[1] = auth.uid()::text);
