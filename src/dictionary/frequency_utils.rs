use std::{
    fs,
    path::{
        Path,
        PathBuf,
    },
};

use zip::ZipArchive;

use crate::{
    core::errors::YomineError,
    dictionary::frequency_manager::get_frequency_dict_dir,
};

pub fn copy_frequency_dictionaries(zip_paths: Vec<PathBuf>) -> Result<usize, YomineError> {
    copy_into(&get_frequency_dict_dir(), zip_paths)
}

fn copy_into(frequency_dir: &Path, zip_paths: Vec<PathBuf>) -> Result<usize, YomineError> {
    // Checked before copying any: a file left here stops a later import with its name.
    for zip_path in &zip_paths {
        ZipArchive::new(fs::File::open(zip_path)?).map_err(|e| {
            YomineError::Custom(format!("{} can't be read: {e}", zip_path.display()))
        })?;
    }

    fs::create_dir_all(frequency_dir)?;

    let mut copied_count = 0;

    for zip_path in zip_paths {
        if let Some(filename) = zip_path.file_name() {
            let destination = frequency_dir.join(filename);

            if destination.exists() {
                println!(
                    "Skipping '{}' - already exists in frequency dictionary folder",
                    filename.to_string_lossy()
                );
                continue;
            }

            if let Err(e) = fs::copy(&zip_path, &destination) {
                fs::remove_file(&destination).ok();
                return Err(e.into());
            }
            copied_count += 1;

            println!(
                "Copied frequency dictionary: {} -> {}",
                zip_path.display(),
                destination.display()
            );
        }
    }

    Ok(copied_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_zip_doesnt_block_importing_a_good_one_with_its_name() {
        let dir = std::env::temp_dir().join(format!("yomine-import-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let (zip, installed) = (dir.join("dictionary.zip"), dir.join("installed"));

        fs::write(&zip, "half a down").unwrap();
        assert!(copy_into(&installed, vec![zip.clone()]).is_err());

        zip::ZipWriter::new(fs::File::create(&zip).unwrap()).finish().unwrap();
        assert_eq!(copy_into(&installed, vec![zip]).unwrap(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
