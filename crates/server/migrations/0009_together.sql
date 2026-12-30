-- Riding together: everybody with the link may join. A ride keeps its own copy of the course, so later changes to the
-- route move no meeting point, and nothing of how it was planned. Of a guest it keeps a name and a distance along
-- the course: never where somebody starts.
CREATE TABLE rides (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  user_id BIGINT UNSIGNED NOT NULL,
  name VARCHAR(100) NOT NULL,
  -- Wall clock at the place where everybody meets
  starts_at DATETIME NOT NULL,
  -- The link is made from the number and this one with the data key; only its digest is kept
  generation INT UNSIGNED NOT NULL,
  token_hash CHAR(64) CHARACTER SET ascii NOT NULL UNIQUE,
  -- JSON, gzip: length, figures and course of the long and, if there is one, the short way
  ways MEDIUMBLOB NOT NULL,
  created_at DATETIME NOT NULL,
  CONSTRAINT rides_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

CREATE TABLE ride_participants (
  id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  ride_id BIGINT UNSIGNED NOT NULL,
  name VARCHAR(40) NOT NULL,
  secret_hash CHAR(64) CHARACTER SET ascii NOT NULL UNIQUE,
  is_short BOOLEAN NOT NULL,
  -- Metres from the start of the course
  at_m INT UNSIGNED NOT NULL,
  created_at DATETIME NOT NULL,
  CONSTRAINT ride_participants_ride FOREIGN KEY (ride_id) REFERENCES rides (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Planning together: the owner of a route hands out a link, people with an account may then change it.
ALTER TABLE routes
  ADD share_generation INT UNSIGNED NOT NULL DEFAULT 0,
  ADD share_hash CHAR(64) CHARACTER SET ascii NULL UNIQUE;

CREATE TABLE route_editors (
  route_id BIGINT UNSIGNED NOT NULL,
  user_id BIGINT UNSIGNED NOT NULL,
  PRIMARY KEY (route_id, user_id),
  KEY route_editors_user (user_id),
  CONSTRAINT route_editors_route FOREIGN KEY (route_id) REFERENCES routes (id) ON DELETE CASCADE,
  CONSTRAINT route_editors_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;

-- Who has a shared route open just now, and where they changed something last.
CREATE TABLE route_presence (
  route_id BIGINT UNSIGNED NOT NULL,
  user_id BIGINT UNSIGNED NOT NULL,
  seen_at DATETIME(3) NOT NULL,
  lon DOUBLE NULL,
  lat DOUBLE NULL,
  PRIMARY KEY (route_id, user_id),
  CONSTRAINT route_presence_route FOREIGN KEY (route_id) REFERENCES routes (id) ON DELETE CASCADE,
  CONSTRAINT route_presence_user FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) DEFAULT CHARSET = utf8mb4 COLLATE = utf8mb4_unicode_ci;
