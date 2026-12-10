use alus::{
    Result,
    commit::Commit,
    logging,
    pointer::{Branch, Pointer},
    pull::Puller,
    repo::Repo,
    utils::EndsWithSlash,
};
use clap::{Parser, Subcommand};
use std::{path::PathBuf, sync::Arc};
use treeup::{
    downloader::{ObjectDownloader, PackfileDownloader, ReqwestDownloader},
    object::Object,
};

#[derive(Parser)]
struct Args {
    #[command(subcommand)]
    command: Commands,

    /// Defaults to /usr
    #[arg(long)]
    usr: Option<PathBuf>,
    /// Defaults to /.alus
    #[arg(long)]
    repo: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Commands {
    /// Permanently switches to a branch.
    Switch {
        pointer: String,
        /// Clone from existing Blobs/Trees locally, if exists.
        /// Useful for installers.
        #[arg(long)]
        clone_from: Option<PathBuf>,
    },
    /// Checks out *one time only*. Useful for inspecting a commit/branch in development.
    Checkout {
        pointer: String,
        /// Clone from existing Blobs/Trees locally, if exists.
        /// Useful for installers.
        #[arg(long)]
        clone_from: Option<PathBuf>,
    },
    /// Refreshes to the latest branch/commit and switches to it.
    /// TLDR: Updates your computer!
    Update,
    Pull {
        pointer: String,
        /// Clone from existing Blobs/Trees locally, if exists.
        /// Useful for installers.
        #[arg(long)]
        clone_from: Option<PathBuf>,
    },
    Commit {
        /// Automatically sets a branch to this commit.
        #[arg(long)]
        branch: Option<String>,
    },
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    Branch {
        name: String,
        new_value: Option<String>,
    },
}

#[derive(Subcommand)]
enum ConfigCommand {
    Remote { url: Option<String> },
    DownloadLimit { limit: Option<u64> },
    ResolveLimit { limit: Option<u64> },
    MaxPackfileInsert { limit: Option<u64> },
    CurrentBranch { branch: Option<String> },
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let repo_path = args.repo.unwrap_or_else(|| PathBuf::from("/.alus"));
    let usr_path = args.usr.unwrap_or_else(|| PathBuf::from("/usr"));
    let repo = Arc::new(Repo::new(repo_path).await?);

    match args.command {
        Commands::Update => {
            let remote = get_remote(&repo)?;
            let blob_downloader = Arc::new(ReqwestDownloader::new(
                &(remote.to_string() + "objects"),
                &(remote.to_string() + "blobs"),
                remote.clone().into(),
            ));
            let packfile_downloader =
                Arc::new(PackfileDownloader::from_downloader(blob_downloader.clone()));

            // Get the latest commit from current
            let branch = get_current_branch(&repo)?;
            let _ = Branch::pull(&repo, branch.clone(), packfile_downloader.clone()).await;
            let commit = resolve_pointer_remote(&repo, branch, packfile_downloader.clone()).await?;

            // Pull
            let tree_puller = Puller::new(repo.clone(), blob_downloader, packfile_downloader, None);
            tree_puller.download_commit(&commit, false).await?;

            // Switch/Checkout
            commit.deploy(&repo, usr_path, &PathBuf::from("/")).await?;
        }
        Commands::Switch {
            pointer,
            clone_from,
        } => {
            let remote = get_remote(&repo)?;
            let clone_from = match clone_from {
                Some(path) => Some(Arc::new(Repo::new(path).await?)),
                None => None,
            };

            let downloader = Arc::new(ReqwestDownloader::new(
                &(remote.to_string() + "objects"),
                &(remote.to_string() + "blobs"),
                remote.into(),
            ));
            let packfile_downloader =
                Arc::new(PackfileDownloader::from_downloader(downloader.clone()));
            let tree_puller = Puller::new(
                repo.clone(),
                downloader,
                packfile_downloader.clone(),
                clone_from,
            );

            // Resolve
            let commit =
                resolve_pointer_remote(&repo, pointer.clone(), packfile_downloader.clone()).await?;

            // Download
            tree_puller.download_commit(&commit, false).await?;

            // Deploy
            commit.deploy(&repo, usr_path, &PathBuf::from("/")).await?;

            // Keep
            repo.config.clone().set_current_branch(pointer)?;
        }
        Commands::Checkout {
            pointer,
            clone_from,
        } => {
            let remote = get_remote(&repo)?;
            let clone_from = match clone_from {
                Some(path) => Some(Arc::new(Repo::new(path).await?)),
                None => None,
            };

            let downloader = Arc::new(ReqwestDownloader::new(
                &(remote.to_string() + "objects"),
                &(remote.to_string() + "blobs"),
                remote.into(),
            ));
            let packfile_downloader =
                Arc::new(PackfileDownloader::from_downloader(downloader.clone()));
            let tree_puller = Puller::new(
                repo.clone(),
                downloader,
                packfile_downloader.clone(),
                clone_from,
            );
            // Resolve
            let commit = resolve_pointer_remote(&repo, pointer, packfile_downloader).await?;

            // Download
            tree_puller.download_commit(&commit, false).await?;

            // Deploy
            commit.deploy(&repo, usr_path, &PathBuf::from("/")).await?;
        }
        Commands::Pull {
            pointer,
            clone_from,
        } => {
            let remote = get_remote(&repo)?;
            let clone_from = match clone_from {
                Some(path) => Some(Arc::new(Repo::new(path).await?)),
                None => None,
            };

            let downloader = Arc::new(ReqwestDownloader::new(
                &(remote.to_string() + "objects"),
                &(remote.to_string() + "blobs"),
                remote.into(),
            ));
            let packfile_downloader =
                Arc::new(PackfileDownloader::from_downloader(downloader.clone()));

            let commit =
                resolve_pointer_remote(&repo, pointer, packfile_downloader.clone()).await?;

            let tree_puller = Puller::new(repo, downloader, packfile_downloader, clone_from);

            tree_puller.download_commit(&commit, false).await?;
        }
        Commands::Commit { branch } => {
            let commit = Commit::create(&repo, &usr_path).await?;

            logging::log("Created commit ".to_string() + &commit.hash()?);

            if let Some(branch_name) = branch {
                Branch::set(&repo, branch_name, commit.hash()?).await?;
            }
        }
        Commands::Config { command } => match command {
            ConfigCommand::Remote { url } => match url {
                Some(url) => repo.config.set_remote(url)?,
                None => logging::log(
                    repo.config
                        .remote()
                        .map(|remote| remote.to_string())
                        .unwrap_or("".to_string()),
                ),
            },
            ConfigCommand::ResolveLimit { limit } => match limit {
                Some(limit) => repo.config.set_resolve_limit(Some(limit))?,
                None => logging::log(repo.config.resolve_limit().to_string()),
            },
            ConfigCommand::MaxPackfileInsert { limit } => match limit {
                Some(limit) => repo.config.set_max_packfile_insert(Some(limit))?,
                None => logging::log(repo.config.max_packfile_insert().to_string()),
            },
            ConfigCommand::DownloadLimit { limit } => match limit {
                Some(limit) => repo.config.set_download_limit(Some(limit))?,
                None => logging::log(repo.config.download_limit().to_string()),
            },
            ConfigCommand::CurrentBranch { branch } => match branch {
                Some(limit) => repo.config.set_current_branch(limit)?,
                None => logging::log(repo.config.current_branch().unwrap_or("".to_string())),
            },
        },
        Commands::Branch { name, new_value } => {
            if let Some(target) = new_value {
                Branch::set(&repo, name, target).await?;
            } else {
                match Branch::get(&repo, name).await? {
                    None => logging::log("Branch not found. Try pulling first."),
                    Some(target) => logging::log(target.target),
                }
            }
        }
    }
    Ok(())
}

async fn resolve_pointer_remote(
    repo: &Repo,
    pointer: String,
    downloader: Arc<impl ObjectDownloader>,
) -> Result<Commit> {
    match Pointer::resolve_all(repo, pointer.clone(), downloader.clone()).await? {
        Some(pointer) => Ok(pointer.pull_commit(repo, downloader).await?),
        None => Err(alus::Error::PointerNotFound(pointer)),
    }
}

fn get_remote(repo: &Repo) -> alus::Result<EndsWithSlash> {
    match repo.config.remote() {
        Some(remote) => Ok(remote.clone()),
        None => Err(alus::Error::NoRemote),
    }
}

fn get_current_branch(repo: &Repo) -> alus::Result<String> {
    match repo.config.current_branch() {
        Some(branch) => Ok(branch),
        None => Err(alus::Error::NoCurrent),
    }
}
