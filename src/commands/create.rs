use std::path::Path;

use anyhow::{Context, Result};

use crate::{
    capsules::{CapsuleOptions, Capsules},
    tools::{ChildProcess, CommandWrapper, FileSystem},
    utils::CapsuleFile,
};

pub(crate) const DEFAULT_COMMAND_LABEL: &str = "capsules.command";

impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn create_a_new_capsule(
        &mut self,
        container_id: &str,
        additional_volumes: Vec<String>,
        init: bool,
        options: &CapsuleOptions,
    ) -> Result<()> {
        if self.capsule_exists(container_id)? {
            anyhow::bail!("Capsule '{}' already exists", container_id);
        }

        let capsule_username = self.fs.env_var("USER")?;

        let volumes_path = self.fs.current_dir()?;
        let home_path = volumes_path
            .join(self.cfg.capsule_home_dir())
            .join(&capsule_username);

        self.fs.create_dir_all(&home_path)?;

        let capsule_file = self.read_capsule_file(&volumes_path.join(".capsules"))?;
        let options = options.with_blueprint_defaults(&capsule_file);
        let blueprint = capsule_file
            .blueprint
            .context("Missing blueprint in capsule.toml")?;

        self.run_capsule_container(
            container_id,
            &blueprint,
            &volumes_path,
            &capsule_username,
            &additional_volumes,
            &options,
        )?;

        let init_script = volumes_path.join(".capsules").join("init.sh");
        if init && self.fs.path_exists(&init_script) {
            self.run_capsule_init(container_id)?;
        }
        Ok(())
    }

    pub(crate) fn read_capsule_file(&self, blueprint_dir: &Path) -> Result<CapsuleFile> {
        let path = blueprint_dir.join("capsule.toml");
        let contents = self.fs.read_to_string(&path)?;
        toml::from_str(&contents).with_context(|| format!("Failed to parse {}", path.display()))
    }

    // The mounts a capsule can get by default. `recreate --with-volumes` treats
    // every other mount as one the user added.
    pub(crate) fn default_run_volumes(&self, volumes_path: &Path) -> Vec<String> {
        let capsule_volume_dir = self.cfg.capsule_volume_dir();
        vec![
            "/dev/shm:/dev/shm:rw".to_string(),
            format!(
                "{}:{}:rw",
                volumes_path.to_str().unwrap(),
                capsule_volume_dir
            ),
            "/dev/snd:/dev/snd:rw".to_string(),
            self.pulse_volume(),
        ]
    }

    fn pulse_volume(&self) -> String {
        let runtime_dir = self
            .fs
            .env_var("XDG_RUNTIME_DIR")
            .unwrap_or_else(|_| "/run/user/1000".to_string());
        format!("{runtime_dir}/pulse:/run/user/host/pulse:rw")
    }

    pub(crate) fn build_run_args(
        &mut self,
        container_id: &str,
        image: &str,
        volumes_path: &Path,
        capsule_username: &str,
        additional_volumes: &[String],
        options: &CapsuleOptions,
    ) -> Vec<String> {
        let volumes_path_as_str = volumes_path.to_str().unwrap().to_string();
        let capsule_volume_dir = self.cfg.capsule_volume_dir();
        let container_volume = format!("{volumes_path_as_str}:{capsule_volume_dir}:rw");
        let capsule_home_dir = self.cfg.capsule_home_dir();
        let capsule_home = format!("{capsule_volume_dir}/{capsule_home_dir}/{capsule_username}");
        let display = self
            .fs
            .env_var("DISPLAY")
            .unwrap_or_else(|_| ":0".to_string());

        let mut args: Vec<String> = vec![
            "run".into(),
            "--init".into(),
            "-d".into(),
            "-h".into(),
            container_id.into(),
            "-e".into(),
            format!("DISPLAY={display}"),
            "--net=host".into(),
            "--userns=keep-id".into(),
            "--user=root".into(),
            "--pids-limit=-1".into(),
            // Turn SELinux off for the capsule, since it can block the mounted folders.
            // Using `:z` instead would relabel the host's own files, even `/dev/shm`.
            "--security-opt".into(),
            "label=disable".into(),
            // Set the home folder instead of letting podman choose, which can give `/`.
            // Podman skips this entry when the image already has the user.
            "--passwd-entry".into(),
            format!("$USERNAME:*:$UID:$GID:$NAME:{capsule_home}:/bin/sh"),
            "-v".into(),
            "/dev/shm:/dev/shm:rw".into(),
            "-v".into(),
            container_volume,
        ];

        if !options.no_gpu {
            args.push("--gpus".into());
            args.push("all".into());
        }

        if !options.no_pulse {
            args.push("-v".into());
            args.push("/dev/snd:/dev/snd:rw".into());
            args.push("-v".into());
            args.push(self.pulse_volume());
        }

        for vol in additional_volumes {
            args.push("-v".into());
            args.push(vol.clone());
        }

        if !options.no_pulse {
            args.push("-e".into());
            args.push("PULSE_SERVER=unix:/run/user/host/pulse/native".into());
        }

        args.push("-e".into());
        args.push(format!("BOOTSTRAP={}.sh", container_id));
        args.push("-e".into());
        args.push(format!(
            "CAPSULE_HOMEDIR={capsule_volume_dir}/{capsule_home_dir}"
        ));
        args.push("-e".into());
        args.push(format!("CAPSULE_USERNAME={}", capsule_username));
        // Set the label only with a `capsule.toml` at hand. Otherwise a recreated
        // capsule keeps the label in its image.
        if let Some(command) = &options.default_command {
            args.push("--label".into());
            args.push(format!("{DEFAULT_COMMAND_LABEL}={command}"));
        }
        args.push("--name".into());
        args.push(format!("capsule-{}", container_id));
        args.push(image.to_string());
        args.push("tail".into());
        args.push("-f".into());
        args.push("/dev/null".into());

        args
    }

    // Call this only with a free name. The cleanup can remove whatever holds it.
    pub(crate) fn start_new_container(
        &mut self,
        container_id: &str,
        run_args: &[String],
    ) -> Result<()> {
        println!("Starting container...");
        let arg_refs: Vec<&str> = run_args.iter().map(|s| s.as_str()).collect();
        let output = self
            .podman_cmd
            .reset()
            .args(&arg_refs)
            .output()
            .context("Failed to execute podman run command")?;

        // Remove only a container that podman now lists. The name was free
        // before, so a listed one is ours.
        if !output.success() && self.capsule_exists(container_id).unwrap_or(false) {
            self.remove_half_made_container(container_id)?;
        }
        let output = output.ensure_success(&format!("Failed to start capsule '{container_id}'"))?;
        println!("Container spun up: {}", output.stdout.trim());
        Ok(())
    }

    // Podman can keep a container that failed to start, and its name with it.
    fn remove_half_made_container(&mut self, container_id: &str) -> Result<()> {
        self.podman_cmd
            .reset()
            .args(&["rm", "--ignore", &format!("capsule-{container_id}")])
            .output()
            .context("Failed to remove half-made container")?;
        Ok(())
    }

    pub(crate) fn run_capsule_container(
        &mut self,
        container_id: &str,
        image: &str,
        volumes_path: &Path,
        capsule_username: &str,
        additional_volumes: &[String],
        options: &CapsuleOptions,
    ) -> Result<()> {
        let args = self.build_run_args(
            container_id,
            image,
            volumes_path,
            capsule_username,
            additional_volumes,
            options,
        );
        self.start_new_container(container_id, &args)
    }

    pub(crate) fn run_capsule_init(&mut self, container_id: &str) -> Result<()> {
        println!("Running init script...");
        let capsule_volume_dir = self.cfg.capsule_volume_dir();
        let exit_code = self
            .podman_cmd
            .reset()
            .args(&["exec", "--user=root"])
            .args(&[&format!("capsule-{}", container_id)])
            .args(&["bash", &format!("{capsule_volume_dir}/.capsules/init.sh")])
            .spawn()
            .context("Failed to spawn init command")?
            .wait_for_exit_code()
            .context("Failed to wait on init command")?;
        if exit_code != 0 {
            eprintln!(
                "Warning: init.sh exited with code {exit_code}. \
                 Capsule '{container_id}' is running but may be only partly set up."
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::{
        capsules::{CapsuleOptions, Capsules},
        tools::tests::{CommandWrapperMock, FileSystemMock, FsCall},
        utils::Config,
    };

    fn assert_run_command(cmd: &str) {
        assert!(cmd.starts_with("podman run --init -d -h foo -e DISPLAY=:99"));
        assert!(cmd.contains("--net=host --userns=keep-id --user=root --pids-limit=-1"));
        assert!(cmd.contains("--security-opt label=disable"));
        assert!(
            cmd.contains("--passwd-entry $USERNAME:*:$UID:$GID:$NAME:/files/home/testuser:/bin/sh")
        );
        assert!(cmd.contains("-v /dev/shm:/dev/shm:rw"));
        assert!(cmd.contains("-v /mock/work:/files:rw"));
        assert!(cmd.contains("--gpus all"));
        assert!(cmd.contains("-v /dev/snd:/dev/snd:rw"));
        assert!(cmd.contains("-v /run/user/1000/pulse:/run/user/host/pulse:rw"));
        assert!(cmd.contains("-e PULSE_SERVER=unix:/run/user/host/pulse/native"));
        assert!(cmd.contains("-e BOOTSTRAP=foo.sh"));
        assert!(cmd.contains("-e CAPSULE_HOMEDIR=/files/home"));
        assert!(cmd.contains("-e CAPSULE_USERNAME=testuser"));
        assert!(cmd.contains("--name capsule-foo"));
        assert!(cmd.ends_with("vaxvms tail -f /dev/null"));
    }

    #[test]
    fn test_spin_a_new_capsule_with_init() {
        let fs_mock = FileSystemMock::new("vaxvms");
        let fs_log = fs_mock.log();
        let podman_mock = CommandWrapperMock::new("podman");
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let options = CapsuleOptions::default();

        let result = caps.create_a_new_capsule("foo", vec![], true, &options);

        assert!(result.is_ok(), "spin failed: {:?}", result.err());

        let calls = fs_log.borrow().clone();
        assert_eq!(calls.len(), 6);
        assert_eq!(calls[0], FsCall::EnvVar("USER".to_string()));
        assert_eq!(
            calls[1],
            FsCall::CreateDirAll(PathBuf::from("/mock/work/home/testuser"))
        );
        assert_eq!(
            calls[2],
            FsCall::ReadToString(PathBuf::from("/mock/work/.capsules/capsule.toml"))
        );
        assert_eq!(calls[3], FsCall::EnvVar("DISPLAY".to_string()));
        assert_eq!(calls[4], FsCall::EnvVar("XDG_RUNTIME_DIR".to_string()));
        assert_eq!(
            calls[5],
            FsCall::PathExists(PathBuf::from("/mock/work/.capsules/init.sh"))
        );

        let log = podman_log.borrow();
        assert_eq!(log.len(), 3);
        assert_eq!(log[0], "podman container list -a --format {{.Names}}");
        assert_run_command(&log[1]);
        assert_eq!(
            log[2],
            "podman exec --user=root capsule-foo bash /files/.capsules/init.sh"
        );
    }

    #[test]
    fn test_spin_a_new_capsule_without_init() {
        let fs_mock = FileSystemMock::new("vaxvms");
        let _fs_log = fs_mock.log();
        let podman_mock = CommandWrapperMock::new("podman");
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let options = CapsuleOptions::default();

        let result = caps.create_a_new_capsule("foo", vec![], false, &options);

        assert!(result.is_ok(), "spin failed: {:?}", result.err());

        let log = podman_log.borrow();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0], "podman container list -a --format {{.Names}}");
        assert_run_command(&log[1]);
    }

    fn create_with_failure(failing_args: &str) -> (anyhow::Result<()>, Vec<String>) {
        let podman_mock = CommandWrapperMock::new("podman").with_failure(failing_args, 125);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("vaxvms"))
            .with_podman(podman_mock);
        let options = CapsuleOptions::default();

        let result = caps.create_a_new_capsule("foo", vec![], true, &options);

        let log = podman_log.borrow().clone();
        (result, log)
    }

    #[test]
    fn test_create_reports_a_failed_start_and_frees_the_name() {
        let (result, log) = create_with_failure("run");

        let error = format!("{:#}", result.expect_err("create should fail"));
        assert!(error.contains("mock run failure"), "{error}");
        assert_eq!(log.len(), 4);
        assert_eq!(log[3], "podman rm --ignore capsule-foo");
    }

    #[test]
    fn test_create_stops_when_the_existence_check_itself_fails() {
        let (result, log) = create_with_failure("container list");

        let error = format!("{:#}", result.expect_err("create should fail"));
        assert!(error.contains("mock container failure"), "{error}");
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn test_create_keeps_the_capsule_when_init_script_fails() {
        let (result, log) = create_with_failure("exec");

        assert!(result.is_ok(), "create failed: {:?}", result.err());
        assert_eq!(log.len(), 3);
    }

    #[test]
    fn test_create_uses_the_options_of_the_blueprint() {
        let podman_mock = CommandWrapperMock::new("podman");
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(
                FileSystemMock::new("vaxvms")
                    .with_capsule_toml(
                        "blueprint = \"vaxvms\"\ncommand = \"dcl\"\ngpu = false\npulse = false",
                    )
                    .without_init_script(),
            )
            .with_podman(podman_mock);

        caps.create_a_new_capsule("foo", vec![], true, &CapsuleOptions::default())
            .unwrap();

        let log = podman_log.borrow();
        assert_eq!(log.len(), 2, "init.sh should be skipped: {log:?}");
        assert!(log[1].contains("--label capsules.command=dcl "));
        assert!(!log[1].contains("--gpus"));
        assert!(!log[1].contains("pulse"));
    }

    #[test]
    fn test_create_rejects_a_misspelled_option() {
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(
                FileSystemMock::new("vaxvms")
                    .with_capsule_toml("blueprint = \"vaxvms\"\ngpus = false"),
            )
            .with_podman(CommandWrapperMock::new("podman"));

        let error = caps
            .create_a_new_capsule("foo", vec![], true, &CapsuleOptions::default())
            .unwrap_err();

        let error = format!("{error:#}");
        assert!(
            error.contains("/mock/work/.capsules/capsule.toml"),
            "{error}"
        );
        assert!(error.contains("unknown field `gpus`"), "{error}");
    }

    #[test]
    fn test_create_mounts_the_audio_socket_of_the_current_user() {
        let podman_mock = CommandWrapperMock::new("podman");
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("vaxvms").with_env("XDG_RUNTIME_DIR", "/run/user/1001"))
            .with_podman(podman_mock);

        caps.create_a_new_capsule("foo", vec![], false, &CapsuleOptions::default())
            .unwrap();

        assert!(podman_log.borrow()[1].contains("-v /run/user/1001/pulse:/run/user/host/pulse:rw"));
    }
}
