-- Every account names the provider whose logins it is one of (docs/cache-fallback.md, 「A provider that holds
-- logins」). Every account the store already holds is a Claude Code login and stays one.

ALTER TABLE "claude_accounts" ADD COLUMN IF NOT EXISTS "provider" text NOT NULL DEFAULT 'claude-code';

-- A name stands apart within one owner's accounts of one provider, so an owner may call their Claude login and
-- their Codex login alike. Its id stays one across every owner and every provider.
DROP INDEX IF EXISTS "claude_accounts_owner_name";

CREATE UNIQUE INDEX "claude_accounts_owner_provider_name"
  ON "claude_accounts" (COALESCE("owner_account", -1), COALESCE("owner_unit", -1), "provider", "name");
