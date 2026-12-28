CREATE TABLE folders (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NOT NULL,
  name VARCHAR(60) NOT NULL,
  created_at DATETIME NOT NULL,
  UNIQUE KEY folders_name (user_id, name),
  CONSTRAINT folders_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Personal routes: nobody but their owner gets to see them, admins included.
CREATE TABLE routes (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NOT NULL,
  folder_id BIGINT UNSIGNED NULL,
  name VARCHAR(100) NOT NULL,
  bike ENUM('road', 'gravel') NOT NULL,
  is_loop BOOLEAN NOT NULL,
  length_m INT UNSIGNED NOT NULL,
  -- NULL: nobody knows the heights
  climb_m INT UNSIGNED NULL,
  asphalt_m INT UNSIGNED NOT NULL,
  rough_m INT UNSIGNED NOT NULL,
  gravel_m INT UNSIGNED NOT NULL,
  unknown_m INT UNSIGNED NOT NULL,
  -- JSON: names of places along the way, and the line with few points for small pictures
  places VARCHAR(2000) NOT NULL,
  outline TEXT NOT NULL,
  -- Points, legs and lines as JSON, gzip
  drawing MEDIUMBLOB NOT NULL,
  -- Counts the changes, so that two devices do not overwrite each other
  version INT UNSIGNED NOT NULL DEFAULT 1,
  picture_id BIGINT UNSIGNED NULL,
  created_at DATETIME NOT NULL,
  updated_at DATETIME NOT NULL,
  KEY routes_list (user_id, updated_at),
  CONSTRAINT routes_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE,
  CONSTRAINT routes_folder FOREIGN KEY (folder_id) REFERENCES folders (id) ON DELETE SET NULL,
  CONSTRAINT routes_picture FOREIGN KEY (picture_id) REFERENCES pictures (id) ON DELETE SET NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
