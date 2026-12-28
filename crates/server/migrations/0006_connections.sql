-- Assistants register themselves (RFC 7591); that alone opens nothing.
CREATE TABLE oauth_clients (
  id CHAR(43) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
  name VARCHAR(64) NOT NULL,
  redirect_uris TEXT NOT NULL,
  created_at DATETIME NOT NULL
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Somebody agreed; the assistant fetches its keys with this once.
CREATE TABLE oauth_codes (
  code_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL PRIMARY KEY,
  client_id CHAR(43) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  user_id BIGINT UNSIGNED NOT NULL,
  access ENUM('read', 'write', 'admin') NOT NULL,
  redirect_uri VARCHAR(500) NOT NULL,
  challenge CHAR(43) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  expires_at DATETIME NOT NULL,
  CONSTRAINT oauth_codes_client FOREIGN KEY (client_id) REFERENCES oauth_clients (id) ON DELETE CASCADE,
  CONSTRAINT oauth_codes_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- An assistant somebody lets into the account. Only digests of its keys are kept.
CREATE TABLE connections (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NOT NULL,
  client_id CHAR(43) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  access ENUM('read', 'write', 'admin') NOT NULL,
  access_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  access_expires_at DATETIME NOT NULL,
  refresh_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  -- The part all refresh tokens of this connection share. With another rest it is an old one, so it was copied.
  family_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  refresh_expires_at DATETIME NOT NULL,
  created_at DATETIME NOT NULL,
  last_used_at DATETIME NULL,
  UNIQUE KEY connections_access (access_hash),
  UNIQUE KEY connections_refresh (refresh_hash),
  UNIQUE KEY connections_one_each (user_id, client_id),
  UNIQUE KEY connections_family (family_hash),
  CONSTRAINT connections_client FOREIGN KEY (client_id) REFERENCES oauth_clients (id) ON DELETE CASCADE,
  CONSTRAINT connections_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
