-- Groups with leaders. Numbered far ahead, so that migrations added at the same time elsewhere do not collide.
CREATE TABLE rider_groups (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  name VARCHAR(60) NOT NULL,
  description VARCHAR(500) NOT NULL,
  -- open: in at once, request: a leader agrees, invite: only through the link
  joining ENUM('open', 'request', 'invite') NOT NULL,
  -- The invitation link is made from the number and this one with the data key; only its digest is kept
  link_generation INT UNSIGNED NOT NULL DEFAULT 0,
  link_hash CHAR(64) CHARACTER SET ascii NULL UNIQUE,
  created_by BIGINT UNSIGNED NULL,
  created_at DATETIME NOT NULL,
  CONSTRAINT groups_creator FOREIGN KEY (created_by) REFERENCES users (id) ON DELETE SET NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE group_members (
  group_id BIGINT UNSIGNED NOT NULL,
  user_id BIGINT UNSIGNED NOT NULL,
  -- requested: asked to join, not yet a member
  role ENUM('leader', 'member', 'requested') NOT NULL,
  created_at DATETIME(3) NOT NULL,
  PRIMARY KEY (group_id, user_id),
  KEY group_members_user (user_id),
  CONSTRAINT group_members_group FOREIGN KEY (group_id) REFERENCES rider_groups (id) ON DELETE CASCADE,
  CONSTRAINT group_members_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE group_folders (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  group_id BIGINT UNSIGNED NOT NULL,
  name VARCHAR(60) NOT NULL,
  UNIQUE KEY group_folders_name (group_id, name),
  CONSTRAINT group_folders_group FOREIGN KEY (group_id) REFERENCES rider_groups (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- A tour is a copy of a course from its meeting point on, without the surroundings of where its route starts and
-- ends. Nothing of the route itself is kept, not even which one it was.
CREATE TABLE group_tours (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  group_id BIGINT UNSIGNED NOT NULL,
  user_id BIGINT UNSIGNED NOT NULL,
  folder_id BIGINT UNSIGNED NULL,
  -- The approved tour this one is a new version of; the old one counts until this one is approved
  replaces_id BIGINT UNSIGNED NULL,
  name VARCHAR(100) NOT NULL,
  meeting_point VARCHAR(100) NOT NULL,
  state ENUM('proposed', 'approved', 'returned') NOT NULL,
  -- Why a leader gave it back
  reason VARCHAR(500) NULL,
  bike ENUM('road', 'gravel') NOT NULL,
  length_m INT UNSIGNED NOT NULL,
  climb_m INT UNSIGNED NULL,
  minutes INT UNSIGNED NOT NULL,
  -- JSON, gzip: [[lon, lat], ...]
  course MEDIUMBLOB NOT NULL,
  -- JSON: a few points of the course for the small picture in lists, and metres by surface
  outline TEXT NOT NULL,
  shares VARCHAR(255) NOT NULL,
  created_at DATETIME NOT NULL,
  KEY group_tours_group (group_id),
  KEY group_tours_user (user_id),
  CONSTRAINT group_tours_group FOREIGN KEY (group_id) REFERENCES rider_groups (id) ON DELETE CASCADE,
  CONSTRAINT group_tours_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE,
  CONSTRAINT group_tours_replaces FOREIGN KEY (replaces_id) REFERENCES group_tours (id) ON DELETE CASCADE,
  CONSTRAINT group_tours_folder FOREIGN KEY (folder_id) REFERENCES group_folders (id) ON DELETE SET NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
