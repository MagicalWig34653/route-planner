-- What the built-in AI was asked and what it cost. The words of a wish are not kept. When an account goes, the
-- numbers stay for the bill, without saying whose they were.
CREATE TABLE ai_wishes (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NULL,
  asked_at DATETIME NOT NULL,
  through_assistant BOOLEAN NOT NULL,
  model VARCHAR(60) NOT NULL,
  input_tokens INT UNSIGNED NOT NULL DEFAULT 0,
  output_tokens INT UNSIGNED NOT NULL DEFAULT 0,
  -- Millionths of a US dollar
  cost_micro_usd BIGINT UNSIGNED NOT NULL DEFAULT 0,
  KEY ai_wishes_user (user_id, asked_at),
  CONSTRAINT ai_wishes_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE SET NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Rounds proposed to an assistant, so that the one the person picks is saved exactly as it was shown.
CREATE TABLE loop_proposals (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NOT NULL,
  made_at DATETIME NOT NULL,
  climb_m INT UNSIGNED NULL,
  -- JSON, gzip: the plan and its lines, as a saved route keeps them
  drawing MEDIUMBLOB NOT NULL,
  KEY loop_proposals_user (user_id),
  CONSTRAINT loop_proposals_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
