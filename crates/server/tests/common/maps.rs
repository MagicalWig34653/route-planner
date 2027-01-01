//! The test area around Wernigerode, put where a server looks for its map data.

use super::Server;
use serde_json::Value;

/// The test area as whole files: kept as ranges of a large file, which are mostly holes here.
pub fn roads(s: &Server) {
    let part = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../app/tests/data/roads/E10_N50.rd5.part"
    ))
    .unwrap();
    let start = 4 + u32::from_le_bytes(part[..4].try_into().unwrap()) as usize;
    let header: Value = serde_json::from_slice(&part[4..start]).unwrap();
    std::fs::create_dir_all(s.dir.join("data/roads")).unwrap();
    let file = std::fs::File::create(s.dir.join("data/roads/E10_N50.rd5")).unwrap();
    file.set_len(header["size"].as_u64().unwrap()).unwrap();
    let mut at = start;
    for range in header["ranges"].as_array().unwrap() {
        let length = range[1].as_u64().unwrap() as usize;
        std::os::unix::fs::FileExt::write_all_at(
            &file,
            &part[at..at + length],
            range[0].as_u64().unwrap(),
        )
        .unwrap();
        at += length;
    }
    std::fs::create_dir_all(s.dir.join("data/terrain")).unwrap();
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../app/tests/data/terrain/terrain.pmtiles"
        ),
        s.dir.join("data/terrain/terrain.pmtiles"),
    )
    .unwrap();
    std::fs::create_dir_all(s.dir.join("data/stops")).unwrap();
    for tile in std::fs::read_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../app/tests/data/stops"
    ))
    .unwrap()
    {
        let tile = tile.unwrap();
        std::fs::copy(tile.path(), s.dir.join("data/stops").join(tile.file_name())).unwrap();
    }
}
