use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::{
    capsules::Capsules,
    tools::{ChildProcess, CommandWrapper, FileSystem},
};

impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn init_container_volume(&mut self, blueprint: &str) -> Result<()> {
        let source_path = self.blueprint_path(blueprint)?;
        let capsule_dir = self.fs.current_dir()?.join(".capsules");

        if self.fs.path_exists(&capsule_dir) {
            anyhow::bail!(
                ".capsules already exists in the current directory. \
                 To build again, run `capsules rebuild {blueprint}`"
            );
        }

        // Copy after the build instead of before it, so a failed build can be
        // tried again.
        self.build_blueprint_image(&source_path)?;
        self.fs.copy_dir(&source_path, &capsule_dir)
    }

    pub(crate) fn blueprint_path(&self, blueprint: &str) -> Result<PathBuf> {
        let path = self.fs.user_config_folder().join(blueprint);
        if !self.fs.path_exists(&path) {
            anyhow::bail!("Blueprint '{blueprint}' not found at {}", path.display());
        }
        Ok(path)
    }

    pub(crate) fn build_blueprint_image(&mut self, source_path: &Path) -> Result<()> {
        let image = self
            .read_capsule_file(source_path)?
            .blueprint
            .context("Missing blueprint in capsule.toml")?;

        let mut tar = self
            .tar_cmd
            .args(&["-czh", "."])
            .current_dir(source_path)
            .stdout(Stdio::piped())
            .spawn()
            .context("Failed to spawn tar")?;

        let capsule_username = self.fs.env_var("USER")?;
        let capsule_volume_dir = self.cfg.capsule_volume_dir();
        let capsule_home_dir = self.cfg.capsule_home_dir();

        let mut podman = self
            .podman_cmd
            .args(&["build"])
            .args(&[
                "--build-arg",
                &format!("CAPSULE_HOMEDIR={capsule_volume_dir}/{capsule_home_dir}"),
            ])
            .args(&[
                "--build-arg",
                &format!("CAPSULE_USERNAME={}", capsule_username),
            ])
            .args(&["-t", &image, "-"])
            .stdin(tar.take_stdout().unwrap())
            .spawn()
            .context("Failed to spawn podman build")?;

        if podman.wait_for_exit_code()? != 0 {
            anyhow::bail!("podman build failed");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::{
        capsules::Capsules,
        tools::tests::{CommandWrapperMock, FileSystemMock, FsCall},
        utils::Config,
    };

    #[test]
    fn test_init_uses_correct_filesystem_and_command_calls() {
        let fs_mock = FileSystemMock::new("os370");
        let fs_log = fs_mock.log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_tar(CommandWrapperMock::new("tar"))
            .with_podman(CommandWrapperMock::new("podman"));

        let result = caps.init_container_volume("os370");

        assert!(result.is_ok());

        let calls = fs_log.borrow().clone();
        assert_eq!(calls.len(), 5);
        assert_eq!(
            calls[0],
            FsCall::PathExists(PathBuf::from("/mock/home/.config/capsules/os370"))
        );
        assert_eq!(
            calls[1],
            FsCall::PathExists(PathBuf::from("/mock/work/.capsules"))
        );
        assert_eq!(
            calls[4],
            FsCall::CopyDir(
                PathBuf::from("/mock/home/.config/capsules/os370"),
                PathBuf::from("/mock/work/.capsules"),
            )
        );

        let tar_line = caps.tar_cmd_ref().command_line();
        assert_eq!(
            tar_line,
            "tar -czh . (cwd: /mock/home/.config/capsules/os370)"
        );
        assert_eq!(
            caps.podman_cmd_ref().command_line(),
            "podman build --build-arg CAPSULE_HOMEDIR=/files/home --build-arg CAPSULE_USERNAME=testuser -t os370 -"
        );
    }

    #[test]
    fn test_init_leaves_nothing_behind_when_the_build_fails() {
        let fs_mock = FileSystemMock::new("os370");
        let fs_log = fs_mock.log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_tar(CommandWrapperMock::new("tar"))
            .with_podman(CommandWrapperMock::new("podman").with_failure("build", 1));

        assert!(caps.init_container_volume("os370").is_err());

        let copied = fs_log
            .borrow()
            .iter()
            .any(|call| matches!(call, FsCall::CopyDir(..)));
        assert!(!copied);
    }
}
