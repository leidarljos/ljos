//! Reuse decoded tiles while one writer holds the tracker pack lock.
//!
//! Several run manifests share an entry bundle. Opening the log, looking
//! up receipts and sealing the tail can each fetch that bundle again.
//! Cache only successful tile reads. Keep the log's root and inclusion
//! checks on every lookup, and read locks and state from the store.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;

use rfc9162_tiles::TileStore;

// Limit the retained paths and payloads as well as the number of map
// entries. A larger log still works, with uncached reads past either cap.
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_TILES: usize = 512;

#[derive(Default)]
struct Tiles {
    entries: BTreeMap<String, Vec<u8>>,
    bytes: usize,
}

impl Tiles {
    fn read(
        &mut self,
        path: &str,
        load: impl FnOnce() -> io::Result<Option<Vec<u8>>>,
    ) -> io::Result<Option<Vec<u8>>> {
        if !path.starts_with("tile/") {
            return load();
        }
        if let Some(bytes) = self.entries.get(path) {
            return Ok(Some(bytes.clone()));
        }
        let Some(bytes) = load()? else {
            return Ok(None);
        };
        let cost = path.len().saturating_add(bytes.len());
        if self.entries.len() < MAX_TILES && cost <= MAX_BYTES - self.bytes {
            self.entries.insert(path.to_owned(), bytes.clone());
            self.bytes += cost;
        }
        Ok(Some(bytes))
    }

    fn forget(&mut self, path: &str) {
        if let Some(bytes) = self.entries.remove(path) {
            self.bytes -= path.len() + bytes.len();
        }
    }
}

pub(super) struct WriterTiles<S> {
    store: S,
    tiles: RefCell<Tiles>,
}

impl<S> WriterTiles<S> {
    pub(super) fn new(store: S) -> Self {
        Self {
            store,
            tiles: RefCell::default(),
        }
    }

    pub(super) fn into_store(self) -> S {
        self.store
    }
}

// Invalidate before a mutation, even if the store reports an error. The
// next read must see what reached the store, including a partial result.
impl<S: TileStore> TileStore for WriterTiles<S> {
    fn get(&self, path: &str) -> io::Result<Option<Vec<u8>>> {
        self.tiles.borrow_mut().read(path, || self.store.get(path))
    }

    fn put(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        self.tiles.borrow_mut().forget(path);
        self.store.put(path, bytes)
    }

    fn create_new(&self, path: &str, bytes: &[u8]) -> io::Result<bool> {
        self.tiles.borrow_mut().forget(path);
        self.store.create_new(path, bytes)
    }

    fn delete(&self, path: &str) -> io::Result<bool> {
        self.tiles.borrow_mut().forget(path);
        self.store.delete(path)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.tiles.borrow_mut().forget(from);
        self.tiles.borrow_mut().forget(to);
        self.store.rename(from, to)
    }

    fn list(&self, prefix: &str) -> io::Result<Vec<String>> {
        self.store.list(prefix)
    }

    fn exists(&self, path: &str) -> io::Result<bool> {
        self.store.exists(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfc9162_tiles::MemoryStore;

    #[test]
    fn only_successful_tile_reads_are_reused() {
        let _env = crate::test_env_read_lock();
        let mut tiles = Tiles::default();
        let path = "tile/entries/000";
        assert_eq!(tiles.read(path, || Ok(None)).unwrap(), None);
        assert!(tiles
            .read(path, || Err(io::Error::other("read failed")))
            .is_err());
        let mut got = tiles.read(path, || Ok(Some(vec![1]))).unwrap().unwrap();
        assert_eq!(got.pop(), Some(1));
        assert_eq!(
            tiles.read(path, || panic!("reread the bundle")).unwrap(),
            Some(vec![1])
        );
        for key in [
            ".state/treeState.lock",
            ".state/treeState",
            "runs/live",
            "blob/data",
        ] {
            for value in [1, 2] {
                assert_eq!(
                    tiles.read(key, || Ok(Some(vec![value]))).unwrap(),
                    Some(vec![value])
                );
            }
        }
        assert_eq!(tiles.entries.len(), 1);
        assert_eq!(tiles.bytes, path.len() + 1);
    }

    #[test]
    fn writes_and_both_ends_of_a_move_invalidate_the_tile() {
        let _env = crate::test_env_read_lock();
        let store = WriterTiles::new(MemoryStore::new());
        let a = "tile/0/000";
        let b = "tile/0/001";
        assert!(store.create_new(a, &[1]).unwrap());
        assert_eq!(store.get(a).unwrap(), Some(vec![1]));
        assert!(!store.create_new(a, &[2]).unwrap());
        assert_eq!(store.tiles.borrow().bytes, 0);
        assert_eq!(store.get(a).unwrap(), Some(vec![1]));
        store.put(a, &[3]).unwrap();
        assert_eq!(store.get(a).unwrap(), Some(vec![3]));
        store.put(b, &[4]).unwrap();
        assert_eq!(store.get(b).unwrap(), Some(vec![4]));
        store.rename(a, b).unwrap();
        assert_eq!(store.tiles.borrow().bytes, 0);
        assert_eq!(store.get(a).unwrap(), None);
        assert_eq!(store.get(b).unwrap(), Some(vec![3]));
        assert_eq!(store.list("tile").unwrap(), vec![b.to_owned()]);
        assert!(store.delete(b).unwrap());
        assert!(!store.exists(b).unwrap());
        assert_eq!(store.get(b).unwrap(), None);
        assert_eq!(store.tiles.borrow().bytes, 0);
    }

    #[test]
    fn both_limits_leave_reads_available_and_eviction_returns_the_space() {
        let _env = crate::test_env_read_lock();
        let mut tiles = Tiles::default();
        for index in 0..MAX_TILES {
            let key = format!("tile/0/{index:03}");
            tiles.read(&key, || Ok(Some(vec![1]))).unwrap();
        }
        let extra = "tile/1/000";
        for value in [2, 3] {
            assert_eq!(
                tiles.read(extra, || Ok(Some(vec![value]))).unwrap(),
                Some(vec![value])
            );
        }
        assert_eq!(tiles.entries.len(), MAX_TILES);
        tiles.forget("tile/0/000");
        tiles.read(extra, || Ok(Some(vec![4]))).unwrap();
        assert_eq!(
            tiles.read(extra, || panic!("cache miss")).unwrap(),
            Some(vec![4])
        );

        let mut tiles = Tiles::default();
        let size = MAX_BYTES - extra.len();
        let data = tiles
            .read(extra, || Ok(Some(vec![5; size])))
            .unwrap()
            .unwrap();
        assert_eq!(data.len(), size);
        assert_eq!(tiles.bytes, MAX_BYTES);
        let next = "tile/1/001";
        assert_eq!(
            tiles.read(next, || Ok(Some(vec![6]))).unwrap(),
            Some(vec![6])
        );
        assert_eq!(tiles.entries.len(), 1);
        tiles.forget(extra);
        assert_eq!(tiles.bytes, 0);
        assert_eq!(
            tiles.read(next, || Ok(Some(vec![7]))).unwrap(),
            Some(vec![7])
        );
        assert_eq!(tiles.bytes, next.len() + 1);
    }
}
