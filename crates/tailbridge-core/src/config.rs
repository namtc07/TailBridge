use crate::models::{AppConfig, CoreError, CoreResult, ScanCache, TunnelsFile};
use crate::platform::default_config_dir;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ConfigStore {
    root: PathBuf,
}

impl ConfigStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_store() -> Self {
        Self::new(default_config_dir())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn tunnels_path(&self) -> PathBuf {
        self.root.join("tunnels.json")
    }

    pub fn scan_cache_path(&self) -> PathBuf {
        self.root.join("scan_cache.json")
    }

    pub fn ensure_dir(&self) -> CoreResult<()> {
        fs::create_dir_all(&self.root).map_err(|e| {
            CoreError::new(
                "CONFIG_IO",
                format!("Không thể tạo thư mục cấu hình {:?}: {e}", self.root),
            )
        })
    }

    fn read_json_or_default<T: DeserializeOwned + Default>(&self, path: &Path) -> CoreResult<T> {
        if !path.exists() {
            return Ok(T::default());
        }
        let content = fs::read_to_string(path).map_err(|e| {
            CoreError::new("CONFIG_IO", format!("Không thể đọc {:?}: {e}", path))
        })?;
        if content.trim().is_empty() {
            return Ok(T::default());
        }
        serde_json::from_str(&content).map_err(|e| {
            CoreError::new(
                "CONFIG_IO",
                format!("File cấu hình {:?} không hợp lệ: {e}", path),
            )
            .with_hint("Hãy kiểm tra lại JSON hoặc xoá file hỏng để TailBridge tạo mới.")
        })
    }

    /// Atomic write: write to temp file in same directory, flush + sync_all, then rename.
    fn write_json_atomic<T: Serialize>(&self, path: &Path, value: &T) -> CoreResult<()> {
        self.ensure_dir()?;
        let payload = serde_json::to_vec_pretty(value).map_err(|e| {
            CoreError::new("CONFIG_IO", format!("Lỗi serialize JSON: {e}"))
        })?;

        let tmp_name = format!(
            ".{}.{}.tmp",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("data"),
            uuid::Uuid::new_v4()
        );
        let tmp_path = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(tmp_name);

        {
            let mut file = File::create(&tmp_path).map_err(|e| {
                CoreError::new("CONFIG_IO", format!("Không thể tạo file tạm {:?}: {e}", tmp_path))
            })?;
            file.write_all(&payload).map_err(|e| {
                CoreError::new("CONFIG_IO", format!("Không thể ghi file tạm {:?}: {e}", tmp_path))
            })?;
            file.sync_all().map_err(|e| {
                CoreError::new("CONFIG_IO", format!("Không thể sync file tạm {:?}: {e}", tmp_path))
            })?;
        }

        // On Windows, rename over an existing file may fail; remove target only right before rename.
        #[cfg(windows)]
        if path.exists() {
            let _ = fs::remove_file(path);
        }

        fs::rename(&tmp_path, path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            CoreError::new(
                "CONFIG_IO",
                format!("Không thể thay thế file {:?}: {e}", path),
            )
        })
    }

    pub fn load_config(&self) -> CoreResult<AppConfig> {
        self.read_json_or_default(&self.config_path())
    }

    pub fn save_config(&self, config: &AppConfig) -> CoreResult<()> {
        self.write_json_atomic(&self.config_path(), config)
    }

    pub fn load_tunnels(&self) -> CoreResult<TunnelsFile> {
        self.read_json_or_default(&self.tunnels_path())
    }

    pub fn save_tunnels(&self, tunnels: &TunnelsFile) -> CoreResult<()> {
        self.write_json_atomic(&self.tunnels_path(), tunnels)
    }

    pub fn load_scan_cache(&self) -> CoreResult<ScanCache> {
        self.read_json_or_default(&self.scan_cache_path())
    }

    pub fn save_scan_cache(&self, cache: &ScanCache) -> CoreResult<()> {
        self.write_json_atomic(&self.scan_cache_path(), cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{NodeConfig, ServiceCategory, ServiceCheck, ServiceCheckKind, TunnelConfig};

    #[test]
    fn roundtrip_config_tunnels_scan_cache() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().to_path_buf());

        let mut cfg = AppConfig::default();
        cfg.demo_mode = true;
        cfg.nodes.insert(
            "node-1".to_string(),
            NodeConfig {
                node_id: "node-1".to_string(),
                alias: Some("Máy chủ nhà".to_string()),
                ssh_user: "nam".to_string(),
                ssh_port: 2222,
                remote_dir: "~/Tài liệu/TailBridge".to_string(),
                disk_mount: "/mnt/data".to_string(),
                enable_gpu: true,
                pinned: true,
                is_termux: false,
            },
        );
        cfg.service_checks.push(ServiceCheck {
            id: "chk-1".to_string(),
            node_id: "node-1".to_string(),
            label: "Web App".to_string(),
            kind: ServiceCheckKind::Http,
            target: "http://100.64.0.10:3000/health".to_string(),
            port: 3000,
            use_https: false,
        });
        store.save_config(&cfg).unwrap();
        let loaded = store.load_config().unwrap();
        assert_eq!(loaded, cfg);

        let mut tf = TunnelsFile::default();
        tf.tunnels.push(TunnelConfig {
            id: "t-1".to_string(),
            node_id: "node-1".to_string(),
            label: "Postgres".to_string(),
            local_port: 15432,
            remote_host: "127.0.0.1".to_string(),
            remote_port: 5432,
            category: ServiceCategory::TcpDb,
            auto_start: false,
        });
        store.save_tunnels(&tf).unwrap();
        assert_eq!(store.load_tunnels().unwrap(), tf);

        let mut cache = ScanCache::default();
        cache.updated_at.insert("node-1".to_string(), "2026-12-22T00:00:00Z".to_string());
        store.save_scan_cache(&cache).unwrap();
        assert_eq!(store.load_scan_cache().unwrap(), cache);
    }
}
