-- Planned training. Numbered with room before it for the stages that are built at the same time.
CREATE TABLE workouts (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NOT NULL,
  -- NULL: a template, not part of the plan
  day DATE NULL,
  name VARCHAR(100) NOT NULL,
  notes VARCHAR(2000) NOT NULL,
  -- JSON: steps with their length and zone, and groups of steps that are repeated
  steps MEDIUMTEXT NOT NULL,
  route_id BIGINT UNSIGNED NULL,
  -- Counts the changes of the content, so that two devices do not overwrite each other. Moving is no such change.
  version INT UNSIGNED NOT NULL DEFAULT 1,
  created_at DATETIME NOT NULL,
  updated_at DATETIME NOT NULL,
  KEY workouts_plan (user_id, day),
  CONSTRAINT workouts_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE,
  CONSTRAINT workouts_route FOREIGN KEY (route_id) REFERENCES routes (id) ON DELETE SET NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
