//! Test fixtures kept as seeds for the fuzz targets in `fuzz/`: written to the
//! folder `ANCLAV_FIXTURES_OUT` names when it is set, nowhere otherwise.

pub(crate) fn save(name: &str, bytes: &[u8]) {
    let Some(dir) = std::env::var_os("ANCLAV_FIXTURES_OUT") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
}
