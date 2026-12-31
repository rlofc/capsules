use std::path::{Path, PathBuf};
use std::{env, fs};

use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    capsule_volume_dir: Option<String>,
    capsule_home_dir: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct CapsuleFile {
    pub blueprint: Option<String>,
    pub command: Option<String>,
    pub gpu: Option<bool>,
    pub pulse: Option<bool>,
}

impl Config {
    #[cfg(test)]
    pub fn new(capsule_volume_dir: Option<String>, capsule_home_dir: Option<String>) -> Self {
        Config {
            capsule_volume_dir,
            capsule_home_dir,
        }
    }

    pub fn load() -> Self {
        let home_dir = env::home_dir().expect("Could not get home directory");
        let config_dir = home_dir.join(".config").join("capsules");
        let config_file = config_dir.join("capsules.toml");

        if let Ok(contents) = fs::read_to_string(&config_file) {
            if let Ok(cfg) = toml::from_str::<Config>(&contents) {
                return cfg;
            }
        }

        Config {
            capsule_volume_dir: None,
            capsule_home_dir: None,
        }
    }

    pub fn capsule_volume_dir(&self) -> &str {
        self.capsule_volume_dir.as_deref().unwrap_or("/files")
    }

    pub fn capsule_home_dir(&self) -> &str {
        self.capsule_home_dir.as_deref().unwrap_or("home")
    }
}

pub fn get_user_config_folder() -> PathBuf {
    let home_dir = env::home_dir().expect("Could not get home directory");
    home_dir.join(".config").join("capsules")
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

pub fn copy_directory(src: &str, dst: &str) -> std::io::Result<()> {
    let src_path = Path::new(src);
    let dst_path = Path::new(dst);

    if src_path.is_dir() {
        fs::create_dir_all(dst_path)?;
        for entry in fs::read_dir(src_path)? {
            let entry = entry?;
            let entry_path = entry.path();
            let new_path = dst_path.join(entry.file_name());

            if entry_path.is_dir() {
                copy_directory(entry_path.to_str().unwrap(), new_path.to_str().unwrap())?;
            } else if !is_same_file(&entry_path, &new_path) {
                // Replace an old copy instead of writing into it. Files from a git
                // clone can be read-only.
                if new_path.symlink_metadata().is_ok() {
                    fs::remove_file(&new_path)?;
                }
                fs::copy(entry_path, new_path)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::copy_directory;
    use std::{env, fs, os::unix::fs::symlink, process};

    #[test]
    fn test_copy_directory_replaces_read_only_files_and_keeps_extra_ones() {
        let root = env::temp_dir().join(format!("capsules-copy-test-{}", process::id()));
        let (src, dst) = (root.join("src"), root.join("dst"));
        fs::create_dir_all(&src).unwrap();
        let blueprint_file = src.join("object");
        fs::write(&blueprint_file, "old").unwrap();
        let mut read_only = fs::metadata(&blueprint_file).unwrap().permissions();
        read_only.set_readonly(true);
        fs::set_permissions(&blueprint_file, read_only.clone()).unwrap();
        let copy = || copy_directory(src.to_str().unwrap(), dst.to_str().unwrap());

        copy().unwrap();
        fs::write(dst.join("extra"), "mine").unwrap();
        fs::remove_file(&blueprint_file).unwrap();
        fs::write(&blueprint_file, "new").unwrap();
        fs::set_permissions(&blueprint_file, read_only).unwrap();
        let second_copy = copy();

        let copied = fs::read_to_string(dst.join("object")).unwrap();
        let extra = fs::read_to_string(dst.join("extra")).unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert!(second_copy.is_ok(), "{second_copy:?}");
        assert_eq!((copied.as_str(), extra.as_str()), ("new", "mine"));
    }

    #[test]
    fn test_copy_directory_keeps_files_when_the_target_links_to_the_source() {
        let root = env::temp_dir().join(format!("capsules-link-test-{}", process::id()));
        let (src, dst) = (root.join("src"), root.join("dst"));
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("Dockerfile"), "FROM x").unwrap();
        symlink(&src, &dst).unwrap();

        let copied = copy_directory(src.to_str().unwrap(), dst.to_str().unwrap());

        let kept = fs::read_to_string(src.join("Dockerfile"));
        fs::remove_dir_all(&root).unwrap();
        assert!(copied.is_ok(), "{copied:?}");
        assert_eq!(kept.unwrap(), "FROM x");
    }
}
