use std::{io, path::PathBuf};
use tokio::fs;

use crate::logging;
use crate::utils::EndsWithSlash;

#[derive(Clone)]
pub struct ConfigWrapper {
    config: Config,
    path: PathBuf,
}

#[derive(Clone, serde::Deserialize, serde::Serialize, Default)]
pub struct Config {
    pub remote: Option<EndsWithSlash>,
    pub current_branch: Option<String>,
    pub download_limit: Option<u64>,
    pub resolve_limit: Option<u64>,
    pub max_packfile_insert: Option<u64>,
}

impl ConfigWrapper {
    pub fn download_limit(&self) -> u64 {
        self.config.download_limit.unwrap_or(128)
    }

    pub fn resolve_limit(&self) -> u64 {
        self.config.resolve_limit.unwrap_or(128)
    }

    pub fn max_packfile_insert(&self) -> u64 {
        self.config.max_packfile_insert.unwrap_or(32 * 1024)
    }

    pub fn remote(&self) -> Option<&EndsWithSlash> {
        self.config.remote.as_ref()
    }

    pub fn set_remote(&self, remote_url: String) -> io::Result<()> {
        let mut config = self.config.clone();
        config.remote = Some(remote_url.into());

        self.write(&config)?;
        Ok(())
    }

    pub fn set_download_limit(&self, limit: Option<u64>) -> io::Result<()> {
        let mut config = self.config.clone();
        config.download_limit = limit;

        self.write(&config)?;
        Ok(())
    }

    pub fn set_resolve_limit(&self, limit: Option<u64>) -> io::Result<()> {
        let mut config = self.config.clone();
        config.resolve_limit = limit;

        self.write(&config)?;
        Ok(())
    }

    pub fn set_max_packfile_insert(&self, limit: Option<u64>) -> io::Result<()> {
        let mut config = self.config.clone();
        config.max_packfile_insert = limit;

        self.write(&config)?;
        Ok(())
    }

    fn write(&self, config: &Config) -> io::Result<()> {
        let raw = serde_json::to_string_pretty(&config)?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.path, raw)?;

        Ok(())
    }

    pub async fn new(path: PathBuf) -> io::Result<Self> {
        let config = if path.exists() {
            let raw = fs::read_to_string(&path).await?;
            serde_json::from_str(&raw)?
        } else {
            Config::default()
        };

        Ok(Self { config, path })
    }

    pub fn set_current_branch(&self, branch: String) -> io::Result<()> {
        logging::debug("Setting current branch...");
        let mut config = self.config.clone();

        config.current_branch = Some(branch);

        self.write(&config)?;
        Ok(())
    }

    pub fn current_branch(&self) -> Option<String> {
        self.config
            .current_branch
            .as_ref()
            .map(|branch| branch.trim().to_string())
    }
}
