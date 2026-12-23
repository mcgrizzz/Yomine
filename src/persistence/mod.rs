use std::{
    fs,
    io,
    path::{
        Path,
        PathBuf,
    },
};

use serde::{
    Deserialize,
    Serialize,
};

pub mod db;
pub mod profiles;

const APP_NAME: &str = "yomine";

pub fn get_app_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("YOMINE_DATA_DIR") {
        let app_dir = PathBuf::from(dir);
        let _ = fs::create_dir_all(&app_dir);
        return app_dir;
    }
    if let Some(data_dir) = dirs::data_local_dir() {
        let app_dir = data_dir.join(APP_NAME);
        let _ = fs::create_dir_all(&app_dir);
        app_dir
    } else {
        PathBuf::from(".")
    }
}

pub fn get_profile_dir() -> PathBuf {
    match profiles::active() {
        profiles::Active::Root => get_app_data_dir(),
        profiles::Active::Named(slug) => {
            let dir = get_app_data_dir().join(profiles::PROFILES_DIR).join(slug);
            let _ = fs::create_dir_all(&dir);
            dir
        }
    }
}

pub fn get_data_file_path(filename: &str) -> PathBuf {
    get_profile_dir().join(filename)
}

pub fn get_shared_file_path(filename: &str) -> PathBuf {
    get_app_data_dir().join(filename)
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);

    fs::write(&tmp, bytes)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

pub fn save_json_at<T: Serialize>(
    data: &T,
    file_path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let json = serde_json::to_string_pretty(data)?;
    atomic_write(file_path, json.as_bytes())?;
    println!("Data saved to: {}", file_path.display());
    Ok(())
}

pub fn load_json_at<T: for<'de> Deserialize<'de> + Default>(
    file_path: &Path,
) -> Result<T, Box<dyn std::error::Error>> {
    if !file_path.exists() {
        return Ok(T::default());
    }

    let json = fs::read_to_string(file_path)?;
    let data: T = serde_json::from_str(&json)?;
    println!("Data loaded from: {}", file_path.display());
    Ok(data)
}

pub fn load_json_at_or_default<T: for<'de> Deserialize<'de> + Default>(file_path: &Path) -> T {
    match load_json_at::<T>(file_path) {
        Ok(data) => data,
        Err(e) => {
            eprintln!("Failed to load {}: {}. Using defaults.", file_path.display(), e);
            T::default()
        }
    }
}

/// As `load_json_at_or_default`, but keeps a copy of a file that can't be read, since the next save
/// replaces it. Returns where the copy is, or why there is none.
pub fn load_json_at_keeping_unreadable<T: for<'de> Deserialize<'de> + Default>(
    file_path: &Path,
) -> (T, Option<io::Result<PathBuf>>) {
    match load_json_at::<T>(file_path) {
        Ok(data) => (data, None),
        Err(e) => {
            eprintln!("Failed to load {}: {e}. Using defaults.", file_path.display());
            (T::default(), Some(keep_copy(file_path)))
        }
    }
}

fn keep_copy(file_path: &Path) -> io::Result<PathBuf> {
    let bytes = fs::read(file_path)?;
    let mut n = 1;
    loop {
        let copy = file_path.with_extension(format!("unreadable-{n}.json"));
        if !copy.exists() {
            atomic_write(&copy, &bytes)?;
            return Ok(copy);
        }
        if fs::read(&copy)? == bytes {
            return Ok(copy);
        }
        n += 1;
    }
}

pub fn save_json<T: Serialize>(data: &T, filename: &str) -> Result<(), Box<dyn std::error::Error>> {
    save_json_at(data, &get_data_file_path(filename))
}

pub fn load_json<T: for<'de> Deserialize<'de> + Default>(
    filename: &str,
) -> Result<T, Box<dyn std::error::Error>> {
    load_json_at(&get_data_file_path(filename))
}

pub fn load_json_or_default<T: for<'de> Deserialize<'de> + Default>(filename: &str) -> T {
    load_json_at_or_default(&get_data_file_path(filename))
}

pub fn delete_data_file(filename: &str) -> Result<(), Box<dyn std::error::Error>> {
    let file_path = get_data_file_path(filename);
    if file_path.exists() {
        fs::remove_file(&file_path)?;
        println!("Deleted: {}", file_path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{
        AtomicU32,
        Ordering,
    };

    use super::*;

    fn scratch(label: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "yomine-atomic-{}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed),
            label
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn replaces_contents_and_leaves_no_temp_file() {
        let dir = scratch("replace");
        let path = dir.join("settings.json");

        atomic_write(&path, b"one").unwrap();
        atomic_write(&path, b"two").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n != "settings.json")
            .collect();
        assert!(leftovers.is_empty(), "temp files left behind: {leftovers:?}");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unreadable_file_is_kept_each_time_it_happens() {
        let dir = scratch("unreadable");
        let path = dir.join("settings.json");
        let load = || {
            let (data, copy) = load_json_at_keeping_unreadable::<Vec<u8>>(&path);
            assert!(data.is_empty());
            copy.unwrap().unwrap()
        };

        fs::write(&path, "first, with the keys").unwrap();
        let first = load();
        assert_eq!(load(), first, "the same damage is kept once");
        save_json_at(&vec![1u8], &path).unwrap();
        fs::write(&path, "second").unwrap();
        let second = load();

        assert_eq!(fs::read_to_string(first).unwrap(), "first, with the keys");
        assert_eq!(fs::read_to_string(second).unwrap(), "second");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn creates_missing_parent_directories() {
        let dir = scratch("nested");
        let path = dir.join("profiles").join("default").join("settings.json");

        atomic_write(&path, b"{}").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "{}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
