-- KALPBOAT - migrasi incremental blueprint v1 (non-destruktif)
-- Jalankan di Dashboard Supabase > SQL Editor SETELAH schema.sql & seed.sql.

BEGIN;

-- ===== 1. PERUBAHAN TABEL YANG SUDAH ADA =====

-- Hapus constraint CHECK lama pada anchors.status_label secara dinamis agar tidak salah nama constraint
DO $$
DECLARE
  r record;
BEGIN
  FOR r IN
    SELECT c.conname
    FROM pg_constraint c
    JOIN pg_class t ON t.oid = c.conrelid
    JOIN pg_namespace n ON n.oid = t.relnamespace
    WHERE n.nspname = 'public'
      AND t.relname = 'anchors'
      AND c.contype = 'c'
      AND pg_get_constraintdef(c.oid) LIKE '%status_label%'
  LOOP
    EXECUTE format('ALTER TABLE public.anchors DROP CONSTRAINT %I', r.conname);
  END LOOP;
END $$;

UPDATE public.anchors
SET status_label = 'AI-Assisted Draft'
WHERE status_label = 'Illustrative (AI-Assisted Draft)';

ALTER TABLE public.anchors
  ALTER COLUMN status_label SET DEFAULT 'AI-Assisted Draft';

ALTER TABLE public.anchors
  ADD CONSTRAINT anchors_status_label_check
  CHECK (status_label IN ('AI-Assisted Draft', 'Human-Reviewed', 'Data-Bound & Verified'));

-- Profil peneliti: tambah afiliasi institusi dan ORCID (role tetap tidak bisa diubah user)
ALTER TABLE public.profiles
  ADD COLUMN IF NOT EXISTS institution text,
  ADD COLUMN IF NOT EXISTS orcid text;

GRANT UPDATE (institution, orcid) ON public.profiles TO authenticated;

-- Codex: tambah tingkat pembacaan
ALTER TABLE public.codex_entries
  ADD COLUMN IF NOT EXISTS reading_level text NOT NULL DEFAULT 'menengah';

DO $$
DECLARE
  r record;
BEGIN
  FOR r IN
    SELECT c.conname
    FROM pg_constraint c
    JOIN pg_class t ON t.oid = c.conrelid
    JOIN pg_namespace n ON n.oid = t.relnamespace
    WHERE n.nspname = 'public'
      AND t.relname = 'codex_entries'
      AND c.contype = 'c'
      AND pg_get_constraintdef(c.oid) LIKE '%reading_level%'
  LOOP
    EXECUTE format('ALTER TABLE public.codex_entries DROP CONSTRAINT %I', r.conname);
  END LOOP;
END $$;

ALTER TABLE public.codex_entries
  ADD CONSTRAINT codex_entries_reading_level_check
  CHECK (reading_level IN ('dasar', 'menengah', 'pakar'));

CREATE INDEX IF NOT EXISTS codex_entries_reading_level_idx
  ON public.codex_entries(reading_level);

-- Chronicles: tanda rekonstruksi ilustratif, disclaimer, dan dukungan lisensi CC-BY-NC-SA
ALTER TABLE public.chronicles
  ADD COLUMN IF NOT EXISTS is_illustrative_reconstruction boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS disclaimer_text text;

DO $$
DECLARE
  r record;
BEGIN
  FOR r IN
    SELECT c.conname
    FROM pg_constraint c
    JOIN pg_class t ON t.oid = c.conrelid
    JOIN pg_namespace n ON n.oid = t.relnamespace
    WHERE n.nspname = 'public'
      AND t.relname = 'chronicles'
      AND c.contype = 'c'
      AND pg_get_constraintdef(c.oid) LIKE '%license%'
  LOOP
    EXECUTE format('ALTER TABLE public.chronicles DROP CONSTRAINT %I', r.conname);
  END LOOP;
END $$;

ALTER TABLE public.chronicles
  ADD CONSTRAINT chronicles_license_check
  CHECK (license IN ('CC-BY 4.0', 'CC-BY-NC', 'CC-BY-NC-SA', 'MIT', 'Apache-2.0', 'Restricted'));

-- ===== 2. TABEL BARU =====

-- Sumber per angka/klaim
CREATE TABLE IF NOT EXISTS public.sources (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  chronicle_id uuid NOT NULL REFERENCES public.chronicles(id) ON DELETE CASCADE,
  anchor_id uuid REFERENCES public.anchors(id) ON DELETE SET NULL,
  target_field text NOT NULL,
  doi_or_url text,
  page_or_table text,
  note text,
  is_verified boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS sources_chronicle_idx ON public.sources(chronicle_id);
CREATE INDEX IF NOT EXISTS sources_anchor_idx ON public.sources(anchor_id);

-- Undangan akses chronicle privat
CREATE TABLE IF NOT EXISTS public.chronicle_invites (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  chronicle_id uuid NOT NULL REFERENCES public.chronicles(id) ON DELETE CASCADE,
  invited_email text NOT NULL,
  invited_user_id uuid REFERENCES auth.users(id) ON DELETE SET NULL,
  role text NOT NULL DEFAULT 'viewer' CHECK (role IN ('viewer', 'editor')),
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS chronicle_invites_chronicle_email_uidx
  ON public.chronicle_invites(chronicle_id, lower(invited_email));
CREATE INDEX IF NOT EXISTS chronicle_invites_email_idx
  ON public.chronicle_invites(lower(invited_email));
CREATE INDEX IF NOT EXISTS chronicle_invites_user_idx
  ON public.chronicle_invites(invited_user_id);

-- Laporan koreksi / penghapusan dari penulis asli
CREATE TABLE IF NOT EXISTS public.reconstruction_reports (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  chronicle_id uuid NOT NULL REFERENCES public.chronicles(id) ON DELETE CASCADE,
  reporter_name text NOT NULL,
  reporter_email text NOT NULL,
  reporter_affiliation text,
  request_type text NOT NULL CHECK (request_type IN ('correction', 'takedown', 'license_issue')),
  reason text NOT NULL,
  status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'reviewed', 'resolved', 'rejected')),
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS reconstruction_reports_chronicle_idx
  ON public.reconstruction_reports(chronicle_id);

-- Peran kontributor standar CRediT
CREATE TABLE IF NOT EXISTS public.contributions (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  chronicle_id uuid NOT NULL REFERENCES public.chronicles(id) ON DELETE CASCADE,
  anchor_id uuid REFERENCES public.anchors(id) ON DELETE SET NULL,
  user_id uuid NOT NULL REFERENCES public.profiles(id) ON DELETE CASCADE,
  credit_role text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS contributions_chronicle_idx ON public.contributions(chronicle_id);
CREATE INDEX IF NOT EXISTS contributions_anchor_idx ON public.contributions(anchor_id);
CREATE INDEX IF NOT EXISTS contributions_user_idx ON public.contributions(user_id);

-- Pertanyaan riset terbuka (anomalies)
CREATE TABLE IF NOT EXISTS public.anomalies (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  chronicle_id uuid NOT NULL REFERENCES public.chronicles(id) ON DELETE CASCADE,
  author_id uuid NOT NULL REFERENCES public.profiles(id) ON DELETE CASCADE,
  title text NOT NULL,
  description text,
  status text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_progress', 'resolved')),
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS anomalies_chronicle_idx ON public.anomalies(chronicle_id);
CREATE INDEX IF NOT EXISTS anomalies_author_idx ON public.anomalies(author_id);

-- Log audit transisi AI -> suntingan manusia
CREATE TABLE IF NOT EXISTS public.ai_audit_logs (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  chronicle_id uuid REFERENCES public.chronicles(id) ON DELETE CASCADE,
  anchor_id uuid REFERENCES public.anchors(id) ON DELETE SET NULL,
  user_id uuid REFERENCES public.profiles(id) ON DELETE SET NULL,
  action text NOT NULL CHECK (action IN ('ai_generated', 'human_edited')),
  diff_summary jsonb,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS ai_audit_logs_chronicle_idx ON public.ai_audit_logs(chronicle_id);
CREATE INDEX IF NOT EXISTS ai_audit_logs_anchor_idx ON public.ai_audit_logs(anchor_id);
CREATE INDEX IF NOT EXISTS ai_audit_logs_user_idx ON public.ai_audit_logs(user_id);

-- ===== 3. HELPER RLS ANTI-REKURSIF =====

-- Memakai SECURITY DEFINER agar policy chronicles dan chronicle_invites tidak saling memicu rekursi (42P17)
-- dan memakai auth.jwt() agar tidak perlu query langsung ke auth.users (42501).
CREATE OR REPLACE FUNCTION public.is_chronicle_owner(cid uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT EXISTS (
    SELECT 1 FROM public.chronicles
    WHERE id = cid AND owner_id = auth.uid()
  );
$$;

CREATE OR REPLACE FUNCTION public.has_chronicle_invite(cid uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT EXISTS (
    SELECT 1 FROM public.chronicle_invites ci
    WHERE ci.chronicle_id = cid
      AND (
        ci.invited_user_id = auth.uid()
        OR (
          coalesce(auth.jwt() ->> 'email', '') <> ''
          AND lower(ci.invited_email) = lower(auth.jwt() ->> 'email')
        )
      )
  );
$$;

CREATE OR REPLACE FUNCTION public.can_read_chronicle(cid uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT EXISTS (
    SELECT 1 FROM public.chronicles c
    WHERE c.id = cid
      AND (c.is_public OR c.owner_id = auth.uid() OR public.has_chronicle_invite(cid))
  );
$$;

CREATE OR REPLACE FUNCTION public.can_edit_chronicle(cid uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT public.is_chronicle_owner(cid)
    OR EXISTS (
      SELECT 1 FROM public.chronicle_invites ci
      WHERE ci.chronicle_id = cid
        AND ci.role = 'editor'
        AND (
          ci.invited_user_id = auth.uid()
          OR (
            coalesce(auth.jwt() ->> 'email', '') <> ''
            AND lower(ci.invited_email) = lower(auth.jwt() ->> 'email')
          )
        )
    );
$$;

-- ===== 4. HAK AKSES & ROW LEVEL SECURITY =====

GRANT ALL ON public.sources, public.chronicle_invites, public.reconstruction_reports,
  public.contributions, public.anomalies, public.ai_audit_logs TO service_role;

REVOKE ALL ON public.sources, public.chronicle_invites, public.reconstruction_reports,
  public.contributions, public.anomalies, public.ai_audit_logs FROM anon, authenticated;

GRANT SELECT ON public.sources, public.contributions, public.anomalies TO anon, authenticated;
GRANT INSERT, UPDATE, DELETE ON public.sources, public.contributions, public.anomalies TO authenticated;
GRANT SELECT, INSERT, UPDATE, DELETE ON public.chronicle_invites TO authenticated;
GRANT INSERT ON public.reconstruction_reports TO anon, authenticated;
GRANT SELECT, UPDATE ON public.reconstruction_reports TO authenticated;
GRANT SELECT, INSERT ON public.ai_audit_logs TO authenticated;

ALTER TABLE public.sources ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.chronicle_invites ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.reconstruction_reports ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.contributions ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.anomalies ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.ai_audit_logs ENABLE ROW LEVEL SECURITY;

-- Perbarui policy baca agar chronicle privat bisa dibaca pemilik dan user yang diundang
DROP POLICY IF EXISTS chronicles_read ON public.chronicles;
CREATE POLICY chronicles_read ON public.chronicles
  FOR SELECT USING (public.can_read_chronicle(id));

DROP POLICY IF EXISTS branches_read ON public.branches;
CREATE POLICY branches_read ON public.branches
  FOR SELECT USING (public.can_read_chronicle(chronicle_id));

DROP POLICY IF EXISTS anchors_read ON public.anchors;
CREATE POLICY anchors_read ON public.anchors
  FOR SELECT USING (
    EXISTS (
      SELECT 1 FROM public.branches b
      WHERE b.id = branch_id AND public.can_read_chronicle(b.chronicle_id)
    )
  );

DROP POLICY IF EXISTS codex_read ON public.codex_entries;
CREATE POLICY codex_read ON public.codex_entries
  FOR SELECT USING (public.can_read_chronicle(chronicle_id));

-- sources
DROP POLICY IF EXISTS sources_read ON public.sources;
CREATE POLICY sources_read ON public.sources
  FOR SELECT USING (public.can_read_chronicle(chronicle_id));

DROP POLICY IF EXISTS sources_write ON public.sources;
CREATE POLICY sources_write ON public.sources
  FOR ALL TO authenticated
  USING (public.can_edit_chronicle(chronicle_id))
  WITH CHECK (public.can_edit_chronicle(chronicle_id));

-- chronicle_invites
DROP POLICY IF EXISTS chronicle_invites_read ON public.chronicle_invites;
CREATE POLICY chronicle_invites_read ON public.chronicle_invites
  FOR SELECT TO authenticated
  USING (
    public.is_chronicle_owner(chronicle_id)
    OR invited_user_id = auth.uid()
    OR (
      coalesce(auth.jwt() ->> 'email', '') <> ''
      AND lower(invited_email) = lower(auth.jwt() ->> 'email')
    )
  );

DROP POLICY IF EXISTS chronicle_invites_insert ON public.chronicle_invites;
CREATE POLICY chronicle_invites_insert ON public.chronicle_invites
  FOR INSERT TO authenticated
  WITH CHECK (public.is_chronicle_owner(chronicle_id));

DROP POLICY IF EXISTS chronicle_invites_update ON public.chronicle_invites;
CREATE POLICY chronicle_invites_update ON public.chronicle_invites
  FOR UPDATE TO authenticated
  USING (public.is_chronicle_owner(chronicle_id))
  WITH CHECK (public.is_chronicle_owner(chronicle_id));

DROP POLICY IF EXISTS chronicle_invites_delete ON public.chronicle_invites;
CREATE POLICY chronicle_invites_delete ON public.chronicle_invites
  FOR DELETE TO authenticated
  USING (public.is_chronicle_owner(chronicle_id));

-- reconstruction_reports (email pelapor hanya boleh dibaca pemilik chronicle)
DROP POLICY IF EXISTS reconstruction_reports_insert ON public.reconstruction_reports;
CREATE POLICY reconstruction_reports_insert ON public.reconstruction_reports
  FOR INSERT TO anon, authenticated
  WITH CHECK (status = 'pending');

DROP POLICY IF EXISTS reconstruction_reports_owner_read ON public.reconstruction_reports;
CREATE POLICY reconstruction_reports_owner_read ON public.reconstruction_reports
  FOR SELECT TO authenticated
  USING (public.is_chronicle_owner(chronicle_id));

DROP POLICY IF EXISTS reconstruction_reports_owner_update ON public.reconstruction_reports;
CREATE POLICY reconstruction_reports_owner_update ON public.reconstruction_reports
  FOR UPDATE TO authenticated
  USING (public.is_chronicle_owner(chronicle_id))
  WITH CHECK (public.is_chronicle_owner(chronicle_id));

-- contributions
DROP POLICY IF EXISTS contributions_read ON public.contributions;
CREATE POLICY contributions_read ON public.contributions
  FOR SELECT USING (public.can_read_chronicle(chronicle_id));

DROP POLICY IF EXISTS contributions_write ON public.contributions;
CREATE POLICY contributions_write ON public.contributions
  FOR ALL TO authenticated
  USING (public.can_edit_chronicle(chronicle_id))
  WITH CHECK (public.can_edit_chronicle(chronicle_id));

-- anomalies
DROP POLICY IF EXISTS anomalies_read ON public.anomalies;
CREATE POLICY anomalies_read ON public.anomalies
  FOR SELECT USING (public.can_read_chronicle(chronicle_id));

DROP POLICY IF EXISTS anomalies_insert ON public.anomalies;
CREATE POLICY anomalies_insert ON public.anomalies
  FOR INSERT TO authenticated
  WITH CHECK (
    author_id = auth.uid()
    AND (
      public.can_edit_chronicle(chronicle_id)
      OR EXISTS (
        SELECT 1 FROM public.chronicles c
        WHERE c.id = chronicle_id AND c.is_public
      )
    )
  );

DROP POLICY IF EXISTS anomalies_update ON public.anomalies;
CREATE POLICY anomalies_update ON public.anomalies
  FOR UPDATE TO authenticated
  USING (author_id = auth.uid() OR public.is_chronicle_owner(chronicle_id))
  WITH CHECK (author_id = auth.uid() OR public.is_chronicle_owner(chronicle_id));

DROP POLICY IF EXISTS anomalies_delete ON public.anomalies;
CREATE POLICY anomalies_delete ON public.anomalies
  FOR DELETE TO authenticated
  USING (author_id = auth.uid() OR public.is_chronicle_owner(chronicle_id));

-- ai_audit_logs
DROP POLICY IF EXISTS ai_audit_logs_read ON public.ai_audit_logs;
CREATE POLICY ai_audit_logs_read ON public.ai_audit_logs
  FOR SELECT TO authenticated
  USING (public.is_chronicle_owner(chronicle_id));

DROP POLICY IF EXISTS ai_audit_logs_insert ON public.ai_audit_logs;
CREATE POLICY ai_audit_logs_insert ON public.ai_audit_logs
  FOR INSERT TO authenticated
  WITH CHECK (
    user_id = auth.uid()
    AND (chronicle_id IS NULL OR public.can_edit_chronicle(chronicle_id))
  );

COMMIT;
