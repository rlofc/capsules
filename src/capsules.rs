use crate::tools::{CommandWrapper, CommandWrapperImpl, FileSystem, FileSystemImpl};
use crate::utils::{CapsuleFile, Config};
use anyhow::{Context, Result};

#[allow(dead_code)]
pub struct Capsules<F: FileSystem, T: CommandWrapper, P: CommandWrapper> {
    pub cfg: Config,
    pub fs: F,
    pub tar_cmd: T,
    pub podman_cmd: P,
}

impl Capsules<FileSystemImpl, CommandWrapperImpl, CommandWrapperImpl> {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            fs: FileSystemImpl,
            tar_cmd: CommandWrapperImpl::new("tar"),
            podman_cmd: CommandWrapperImpl::new("podman"),
        }
    }
}

#[allow(dead_code)]
impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn with_fs<F2: FileSystem>(self, fs: F2) -> Capsules<F2, T, P> {
        Capsules {
            cfg: self.cfg,
            fs,
            tar_cmd: self.tar_cmd,
            podman_cmd: self.podman_cmd,
        }
    }
    pub fn with_tar<T2: CommandWrapper>(self, tar_cmd: T2) -> Capsules<F, T2, P> {
        Capsules {
            cfg: self.cfg,
            fs: self.fs,
            tar_cmd,
            podman_cmd: self.podman_cmd,
        }
    }
    pub fn with_podman<P2: CommandWrapper>(self, podman_cmd: P2) -> Capsules<F, T, P2> {
        Capsules {
            cfg: self.cfg,
            fs: self.fs,
            tar_cmd: self.tar_cmd,
            podman_cmd,
        }
    }

    pub(crate) fn capsule_exists(&mut self, container_id: &str) -> Result<bool> {
        // List the names instead of asking `podman container exists`. Its exit
        // code 1 can mean "no" or that podman itself is broken.
        let output = self
            .podman_cmd
            .reset()
            .args(&["container", "list", "-a", "--format", "{{.Names}}"])
            .output()
            .context("Failed to check container existence")?
            .ensure_success(&format!(
                "Failed to check if capsule '{container_id}' exists"
            ))?;
        let name = format!("capsule-{container_id}");
        Ok(output.stdout.lines().any(|line| line == name))
    }

    pub fn fs_ref(&self) -> &F {
        &self.fs
    }
    pub fn tar_cmd_ref(&self) -> &T {
        &self.tar_cmd
    }
    pub fn podman_cmd_ref(&self) -> &P {
        &self.podman_cmd
    }
}

#[derive(Default, Clone)]
pub struct CapsuleOptions {
    pub no_gpu: bool,
    pub no_pulse: bool,
    pub default_command: Option<String>,
}

impl CapsuleOptions {
    pub fn with_blueprint_defaults(&self, capsule_file: &CapsuleFile) -> Self {
        Self {
            no_gpu: self.no_gpu || capsule_file.gpu == Some(false),
            no_pulse: self.no_pulse || capsule_file.pulse == Some(false),
            default_command: Some(capsule_file.command.clone().unwrap_or_default()),
        }
    }
}
