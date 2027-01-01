-- An empty value is an explicit revocation and masks any environment value.
-- Keeping the original NOT NULL constraint preserves compatibility with prior releases.
ALTER TABLE admin_secrets ADD COLUMN origin text;
ALTER TABLE admin_secrets ADD COLUMN verified_at timestamptz;

-- The fixed profiles always send credentials to these origins. Existing custom
-- credentials have no trustworthy destination history and remain unbound until
-- an administrator re-enters and verifies them.
UPDATE admin_secrets SET origin = 'https://openrouter.ai'
 WHERE key = 'RED_LETTER_OPENROUTER_KEY' AND value <> '';
UPDATE admin_secrets SET origin = 'https://generativelanguage.googleapis.com'
 WHERE key = 'RED_LETTER_GEMINI_KEY' AND value <> '';
