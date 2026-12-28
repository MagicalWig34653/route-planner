-- Files somebody handed to a bike computer by link. Only a digest of the address is kept.
CREATE TABLE shared_links (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  token_hash CHAR(64) CHARACTER SET ascii NOT NULL UNIQUE,
  gpx MEDIUMBLOB NOT NULL,
  size INT UNSIGNED NOT NULL,
  created_at DATETIME NOT NULL,
  expires_at DATETIME NOT NULL,
  KEY shared_links_expires (expires_at)
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Brakes, shared by all replicas: one row per counted attempt, forgotten after a day.
CREATE TABLE attempts (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  key_hash CHAR(64) CHARACTER SET ascii NOT NULL,
  attempted_at DATETIME(3) NOT NULL,
  KEY attempts_key (key_hash, attempted_at),
  KEY attempts_time (attempted_at)
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Bytes sent per month, for the overview of the operator.
CREATE TABLE traffic (
  month CHAR(7) CHARACTER SET ascii NOT NULL,
  kind VARCHAR(16) CHARACTER SET ascii NOT NULL,
  bytes BIGINT UNSIGNED NOT NULL,
  PRIMARY KEY (month, kind)
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
