//! Persistent content-addressed L2 disk cache for expensive intermediate DAG node outputs.
//!
//! Stores each node's `PortMap` as a canonical JSON envelope keyed by its 32-byte BLAKE3
//! cache key (`<cache_dir>/<hex>.dacache`) using atomic write-then-rename for crash safety.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use da_plugin_sdk::WirePortData;

use crate::port::{PortData, PortMap};

#[derive(Debug, Clone)]
pub struct DiskCache {
    dir: PathBuf,
}

impl DiskCache {
    pub fn new(dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn entry_path(&self, key: &[u8; 32]) -> PathBuf {
        let hex = blake3::Hash::from_bytes(*key).to_hex();
        self.dir.join(format!("{hex}.dacache"))
    }

    /// Loads a cached `PortMap` from disk if present and valid.
    pub fn get(&self, key: &[u8; 32]) -> Option<PortMap> {
        let path = self.entry_path(key);
        let bytes = fs::read(path).ok()?;
        let wire: BTreeMap<String, Vec<WirePortData>> = serde_json::from_slice(&bytes).ok()?;
        let mut map = PortMap::new();
        for (port_name, values) in wire {
            for v in values {
                map.push(port_name.clone(), PortData::from_wire(v));
            }
        }
        Some(map)
    }

    /// Atomically persists a `PortMap` to disk under `key`.
    pub fn put(&self, key: &[u8; 32], ports: &PortMap) -> std::io::Result<()> {
        let wire: BTreeMap<String, Vec<WirePortData>> = ports
            .iter()
            .map(|(k, vals)| (k.clone(), vals.iter().map(PortData::to_wire).collect()))
            .collect();
        let bytes = serde_json::to_vec(&wire)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        let final_path = self.entry_path(key);
        let tmp_path = final_path.with_extension(format!("tmp.{}", std::process::id()));
        fs::write(&tmp_path, bytes)?;
        // Replace target cleanly on Windows & POSIX.
        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(tmp_path, final_path)?;
        Ok(())
    }
}
