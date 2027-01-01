-- A mark the app gives to each time something is added. The same request again, after its answer got lost, adds nothing.
ALTER TABLE workouts
  ADD COLUMN request VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NULL,
  ADD KEY workouts_request (user_id, request);
