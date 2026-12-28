-- Pictures, each complete in exactly one place: in `content`, or in S3 under `object_key`.
CREATE TABLE pictures (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NOT NULL,
  content_type VARCHAR(40) CHARACTER SET ascii NOT NULL,
  size INT UNSIGNED NOT NULL,
  sha256 CHAR(64) CHARACTER SET ascii NOT NULL,
  store ENUM('database', 's3') NOT NULL,
  content MEDIUMBLOB NULL,
  object_key VARCHAR(100) CHARACTER SET ascii COLLATE ascii_bin NULL,
  -- Could not be moved: it stays where it is, and the move goes on without it.
  has_problem BOOLEAN NOT NULL DEFAULT FALSE,
  created_at DATETIME NOT NULL,
  KEY pictures_store (store, has_problem),
  CONSTRAINT pictures_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Objects in S3 that nobody needs any more, or that would not be needed if a move broke off right now.
CREATE TABLE picture_leftovers (
  object_key VARCHAR(100) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
  remove_after DATETIME NOT NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
