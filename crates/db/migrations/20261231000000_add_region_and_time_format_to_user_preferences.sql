ALTER TABLE public.user_preferences
  ADD COLUMN IF NOT EXISTS time_format character varying NOT NULL DEFAULT '24h',
  ADD COLUMN IF NOT EXISTS region character varying NOT NULL DEFAULT 'br';
