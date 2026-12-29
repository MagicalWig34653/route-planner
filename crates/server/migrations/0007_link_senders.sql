-- Who made a link, as a keyed digest: one sender may not use up the room of everybody else.
ALTER TABLE shared_links
  ADD COLUMN sender_hash CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NULL,
  ADD COLUMN is_from_account BOOLEAN NOT NULL DEFAULT FALSE,
  ADD KEY shared_links_sender (sender_hash);
