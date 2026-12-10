-- The record of which bundle a role's declaration has given it (docs/store.md, 「Its seeds」), so a bundle the
-- policy adds to a declared role reaches a store that already holds that role, and one the owner takes off
-- afterwards stays off.
CREATE TABLE IF NOT EXISTS "role_bundle_seeded" (
    "role" text NOT NULL,
    "bundle" text NOT NULL
);

ALTER TABLE "role_bundle_seeded" DROP CONSTRAINT IF EXISTS "role_bundle_seeded_pkey";
ALTER TABLE "role_bundle_seeded" ADD CONSTRAINT "role_bundle_seeded_pkey" PRIMARY KEY ("role", "bundle");

-- Every bundle a role holds as this migration runs counts as given: a store settling after it adds only what the
-- policy declares beyond them, and nothing an owner took off before it comes back.
INSERT INTO "role_bundle_seeded" ("role", "bundle")
SELECT r."name", b."value"
  FROM "roles" AS r, jsonb_array_elements_text(r."bundles"::jsonb) AS b("value")
ON CONFLICT DO NOTHING;
