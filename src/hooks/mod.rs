mod sandbox;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use tokio::fs;

use crate::hooks::sandbox::SandboxInstance;

const HOOKS_PATH: &str = "share/alus/hooks";

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Hook {
    pub description: String,
    #[serde(default)]
    unsandboxed: bool,

    /// Paths to watch for changes. On change, rerun this Hook.
    /// TODO: Actually implement this. As of current, this is always reexecuted.
    #[serde(default)]
    pub watch: Vec<PathBuf>,

    #[serde(default)]
    permissions: HashMap<PathBuf, Permission>,

    /// Will be ran with sh -c
    exec: String,
}

impl Hook {
    pub async fn run(&self, usr: PathBuf, host_sysroot: &Path, hash: &str) -> crate::Result<()> {
        let mut sandbox = SandboxInstance::prepare(usr, host_sysroot).await?;
        sandbox.env.insert("ALUS_COMMIT_HASH".into(), hash.into());

        for (path, permission) in self.permissions.iter() {
            let read_only = match permission {
                Permission::ReadOnly => true,
                Permission::ReadWrite => false,
            };
            if path == &PathBuf::from("usr") {
                sandbox.with_usr_ro(read_only);
            } else {
                sandbox.with_mount(path.to_owned(), read_only);
            }
        }

        if self.unsandboxed {
            sandbox.run_unsandboxed(&self.exec)?;
        } else {
            sandbox.run_sandboxed(&self.exec)?;
        }

        Ok(())
    }

    pub async fn load_hooks(prefix: &Path) -> crate::Result<Vec<Hook>> {
        if !prefix.join(HOOKS_PATH).exists() {
            return Ok(Vec::new());
        }

        let mut hooks = Vec::new();
        let mut read_dir = fs::read_dir(prefix.join(HOOKS_PATH)).await?;
        while let Some(entry) = read_dir.next_entry().await? {
            if entry.file_name().to_string_lossy().ends_with(".toml") {
                let raw = fs::read_to_string(entry.path()).await?;
                hooks.push((entry.path(), toml::from_str(&raw)?));
            }
        }

        hooks.sort_by_key(|(p, _h)| p.clone().into_os_string());

        Ok(hooks.into_iter().map(|(_, h)| h).collect())
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub enum Permission {
    #[serde(rename = "ro")]
    ReadOnly,
    #[serde(rename = "rw")]
    ReadWrite,
}
