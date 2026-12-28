//! Blocks of map files from S3, kept on the disk of this server up to a limit. The longest unused go first.

use crate::error::Result;
use bytes::Bytes;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Index {
    blocks: HashMap<String, (u64, u64)>,
    by_use: BTreeMap<u64, String>,
    size: u64,
    clock: u64,
}

impl Index {
    fn used(&mut self, key: &str) {
        self.clock += 1;
        if let Some((_, last)) = self.blocks.get_mut(key) {
            let key = self.by_use.remove(last).unwrap_or_else(|| key.into());
            *last = self.clock;
            self.by_use.insert(self.clock, key);
        }
    }

    fn remove(&mut self, key: &str) {
        if let Some((size, last)) = self.blocks.remove(key) {
            self.by_use.remove(&last);
            self.size -= size;
        }
    }

    fn add(&mut self, key: String, size: u64) {
        self.remove(&key);
        self.clock += 1;
        self.size += size;
        self.by_use.insert(self.clock, key.clone());
        self.blocks.insert(key, (size, self.clock));
    }

    /// Makes room and says which files have to go.
    fn shrink(&mut self, limit: u64) -> Vec<String> {
        let mut gone = Vec::new();
        while self.size > limit
            && let Some((_, key)) = self.by_use.pop_first()
        {
            if let Some((size, _)) = self.blocks.remove(&key) {
                self.size -= size;
            }
            gone.push(key);
        }
        gone
    }
}

pub struct BlockCache {
    folder: PathBuf,
    limit: u64,
    index: Mutex<Index>,
    /// Several requests for the same block fetch it once.
    loading: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

fn existing(folder: &Path) -> std::io::Result<Index> {
    std::fs::create_dir_all(folder)?;
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = entry.metadata()?;
        if name.ends_with(".new") {
            std::fs::remove_file(entry.path())?;
        } else if name.ends_with(".block") && meta.is_file() {
            found.push((meta.modified()?, name, meta.len()));
        }
    }
    found.sort();
    let mut index = Index::default();
    for (_, name, size) in found {
        index.add(name, size);
    }
    Ok(index)
}

impl BlockCache {
    /// `limit` 0, or a folder that cannot be written: every block comes from S3.
    pub fn open(folder: &Path, limit: u64) -> Self {
        let (index, limit) = match existing(folder) {
            Ok(index) => (index, limit),
            Err(e) if limit > 0 => {
                tracing::warn!("no cache for map files in {}: {e}", folder.display());
                (Index::default(), 0)
            }
            Err(_) => (Index::default(), 0),
        };
        Self {
            folder: folder.into(),
            limit,
            index: Mutex::new(index),
            loading: Mutex::default(),
        }
    }

    async fn read(&self, key: &str) -> Option<Bytes> {
        let size = {
            let mut index = self.index.lock().expect("no panics while locked");
            index.used(key);
            index.blocks.get(key)?.0
        };
        match tokio::fs::read(self.folder.join(key)).await {
            Ok(block) if block.len() as u64 == size => Some(block.into()),
            _ => {
                self.index
                    .lock()
                    .expect("no panics while locked")
                    .remove(key);
                None
            }
        }
    }

    async fn write(&self, key: String, block: &Bytes) -> std::io::Result<()> {
        let new = self.folder.join(format!("{key}.new"));
        tokio::fs::write(&new, block).await?;
        tokio::fs::rename(&new, self.folder.join(&key)).await?;
        let gone = {
            let mut index = self.index.lock().expect("no panics while locked");
            index.add(key, block.len() as u64);
            index.shrink(self.limit)
        };
        for key in gone {
            let _ = tokio::fs::remove_file(self.folder.join(key)).await;
        }
        Ok(())
    }

    pub async fn get(
        &self,
        key: String,
        load: impl Future<Output = Result<Bytes>>,
    ) -> Result<Bytes> {
        if self.limit == 0 {
            return load.await;
        }
        let key = format!("{key}.block");
        if let Some(block) = self.read(&key).await {
            return Ok(block);
        }
        let turn = {
            let mut loading = self.loading.lock().expect("no panics while locked");
            loading.entry(key.clone()).or_default().clone()
        };
        let result = {
            let _mine = turn.lock().await;
            match self.read(&key).await {
                Some(block) => Ok(block),
                None => match load.await {
                    Ok(block) => {
                        if let Err(e) = self.write(key.clone(), &block).await {
                            tracing::warn!("map cache: {e}");
                        }
                        Ok(block)
                    }
                    Err(e) => Err(e),
                },
            }
        };
        let mut loading = self.loading.lock().expect("no panics while locked");
        // This one and the map itself: nobody else is waiting.
        if Arc::strong_count(&turn) <= 2 {
            loading.remove(&key);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rp-cache-{name}-{}",
            crate::crypto::hex(&crate::crypto::random_bytes::<6>())
        ))
    }

    #[tokio::test]
    async fn the_longest_unused_block_goes_first_also_after_a_restart() {
        let dir = folder("order");
        let cache = BlockCache::open(&dir, 25);
        let block = |c: u8| async move { Ok(Bytes::from(vec![c; 10])) };
        for key in ["a", "b"] {
            cache
                .get(key.into(), block(key.as_bytes()[0]))
                .await
                .unwrap();
        }
        let never = || async { panic!("is in the cache") };
        cache.get("a".into(), never()).await.unwrap();
        cache.get("c".into(), block(b'c')).await.unwrap();
        let loads = AtomicU32::new(0);
        let again = async {
            loads.fetch_add(1, Ordering::Relaxed);
            block(b'b').await
        };
        assert_eq!(cache.get("b".into(), again).await.unwrap()[0], b'b');
        assert_eq!(loads.load(Ordering::Relaxed), 1, "b was the longest unused");
        drop(cache);
        let cache = BlockCache::open(&dir, 25);
        assert_eq!(cache.get("c".into(), never()).await.unwrap()[0], b'c');
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn many_requests_for_one_block_load_it_once() {
        let dir = folder("once");
        let cache = BlockCache::open(&dir, 1000);
        let loads = AtomicU32::new(0);
        let one = || {
            cache.get("a".into(), async {
                loads.fetch_add(1, Ordering::Relaxed);
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                Ok(Bytes::from_static(b"block"))
            })
        };
        let all = futures::future::join_all((0..20).map(|_| one())).await;
        assert!(all.iter().all(|r| r.as_ref().unwrap() == "block"));
        assert_eq!(loads.load(Ordering::Relaxed), 1);
        assert!(cache.loading.lock().unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
