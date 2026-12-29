-- How much is stored where, as last measured in each month.
CREATE TABLE storage_use (
  month CHAR(7) CHARACTER SET ascii NOT NULL,
  kind ENUM('database', 'map_folder', 'map_s3', 'pictures_s3') NOT NULL,
  bytes BIGINT UNSIGNED NOT NULL,
  PRIMARY KEY (month, kind)
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
