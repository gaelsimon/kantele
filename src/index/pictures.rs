//! Pictures of artists, from a folder of images named after them.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;

use crate::index::artwork::{self, Artwork};
use crate::index::{fold, identity};
use crate::object::ObjectId;

/// What a name may hold and a file name on some file system may not.
const NOT_IN_A_FILE_NAME: [char; 7] = [':', '?', '*', '"', '<', '>', '|'];

/// One image as a listing says it: name, size, when it changed.
type Entry = (String, u64, Option<std::time::SystemTime>);

/// The images of a folder as a listing says them.
pub type Listed = Vec<Entry>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pictures {
    listed: Listed,
    held: Vec<(ObjectId, Artwork)>,
    by_name: HashMap<String, usize>,
    by_id: HashMap<ObjectId, usize>,
}

impl Pictures {
    /// What the folder itself holds by way of images, in name order, without opening one.
    pub fn listing(folder: &Path) -> std::io::Result<Listed> {
        let mut listed: Listed = std::fs::read_dir(folder)?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name().to_str()?.to_owned();
                let metadata = entry.metadata().ok()?;
                crate::index::is_image(&name)
                    .then(|| (name, metadata.len(), metadata.modified().ok()))
            })
            .collect();
        listed.sort();
        Ok(listed)
    }

    /// Every image in the folder itself. One that is neither a JPEG nor a PNG inside is left out.
    pub fn read(folder: &Path) -> std::io::Result<Self> {
        Ok(Self::read_keeping(folder, &Self::default())?.0)
    }

    /// The same, opening only the files `held` does not describe as the folder lists them now,
    /// and how many that was.
    pub fn read_keeping(folder: &Path, held: &Self) -> std::io::Result<(Self, usize)> {
        let listed = Self::listing(folder)?;
        let mut pictures = Self::default();
        let mut opened = 0;
        // In name order: of two pictures of one artist, the same one wins on every box.
        for entry in &listed {
            let path = folder.join(&entry.0);
            let Some(key) = path.file_stem().and_then(OsStr::to_str).map(key) else {
                continue;
            };
            if key.is_empty() || pictures.by_name.contains_key(&key) {
                continue;
            }
            let artwork = match held.kept(&key, &path, entry) {
                Some(kept) => kept.clone(),
                None => {
                    opened += 1;
                    let Some(described) = artwork::describe(&path) else {
                        continue;
                    };
                    described
                }
            };
            let id = identity::picture(&key);
            pictures.by_id.insert(id.clone(), pictures.held.len());
            pictures.by_name.insert(key, pictures.held.len());
            pictures.held.push((id, artwork));
        }
        pictures.listed = listed;
        Ok((pictures, opened))
    }

    /// What is held of one file, where the folder lists it as it did when that was read.
    fn kept(&self, key: &str, path: &Path, entry: &Entry) -> Option<&Artwork> {
        let (_, artwork) = &self.held[*self.by_name.get(key)?];
        let listed_the_same = self.listed.binary_search(entry).is_ok();
        (listed_the_same && artwork.source.path() == path).then_some(artwork)
    }

    pub fn of(&self, name: &str) -> Option<(&ObjectId, &Artwork)> {
        if self.held.is_empty() {
            return None;
        }
        let (id, artwork) = &self.held[*self.by_name.get(&key(name))?];
        Some((id, artwork))
    }

    pub fn artwork(&self, id: &ObjectId) -> Option<&Artwork> {
        self.by_id.get(id).map(|at| &self.held[*at].1)
    }

    /// What the folder listed when these were read.
    pub fn listed(&self) -> &Listed {
        &self.listed
    }

    pub fn len(&self) -> usize {
        self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

/// What a name and the file named after it share, whatever the file system made of the name.
fn key(name: &str) -> String {
    fold(&name.replace(NOT_IN_A_FILE_NAME, " "))
        .trim_end_matches(['.', ' '])
        .to_owned()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const JPEG: [u8; 11] = [
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01, 0xF4, 0x02, 0x58,
    ];

    struct Folder(PathBuf);

    impl Folder {
        fn holding(name: &str, files: &[&str]) -> Self {
            let path = std::env::temp_dir()
                .join(format!("kantele-pictures-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("creating the folder");
            for file in files {
                std::fs::write(path.join(file), JPEG).expect("writing a picture");
            }
            Self(path)
        }

        fn read(&self) -> Pictures {
            Pictures::read(&self.0).expect("the folder is read")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn file_of(pictures: &Pictures, name: &str) -> Option<String> {
        let (_, artwork) = pictures.of(name)?;
        Some(
            artwork
                .source
                .path()
                .file_name()?
                .to_string_lossy()
                .into_owned(),
        )
    }

    #[test]
    fn an_artist_has_the_picture_named_after_them() {
        let folder = Folder::holding("named", &["Jimi Hendrix.jpg", "Nina Simone.png"]);
        let pictures = folder.read();
        assert_eq!(
            file_of(&pictures, "Jimi Hendrix").as_deref(),
            Some("Jimi Hendrix.jpg")
        );
        assert_eq!(file_of(&pictures, "Miles Davis"), None);
    }

    #[test]
    fn case_and_accents_do_not_keep_a_picture_from_its_artist() {
        let folder = Folder::holding("folded", &["bjork.JPG", "Beyoncé.jpeg"]);
        let pictures = folder.read();
        assert_eq!(file_of(&pictures, "Björk").as_deref(), Some("bjork.JPG"));
        assert_eq!(
            file_of(&pictures, "BEYONCE").as_deref(),
            Some("Beyoncé.jpeg")
        );
    }

    #[test]
    fn a_name_no_file_can_carry_is_matched_by_what_the_file_was_named_instead() {
        let folder = Folder::holding("unwritable", &["AC_DC.jpg", "Therapy_.jpg", "R.E.M.jpg"]);
        let pictures = folder.read();
        assert_eq!(file_of(&pictures, "AC/DC").as_deref(), Some("AC_DC.jpg"));
        assert_eq!(
            file_of(&pictures, "Therapy?").as_deref(),
            Some("Therapy_.jpg")
        );
        assert_eq!(file_of(&pictures, "R.E.M.").as_deref(), Some("R.E.M.jpg"));
    }

    #[test]
    fn a_dot_inside_a_name_is_not_an_extension() {
        let folder = Folder::holding("dotted", &["St. Vincent.jpg"]);
        assert_eq!(
            file_of(&folder.read(), "St. Vincent").as_deref(),
            Some("St. Vincent.jpg")
        );
    }

    #[test]
    fn of_two_pictures_of_one_artist_the_first_by_name_is_kept() {
        let folder = Folder::holding(
            "twice",
            &["Fela Kuti.png", "Fela Kuti.jpg", "fela kuti.jpeg"],
        );
        let pictures = folder.read();
        assert_eq!(pictures.len(), 1);
        assert_eq!(
            file_of(&pictures, "Fela Kuti").as_deref(),
            Some("Fela Kuti.jpg")
        );
    }

    #[test]
    fn a_file_that_is_no_image_inside_and_a_folder_are_left_out() {
        let folder = Folder::holding("others", &["Sun Ra.jpg", "notes.txt"]);
        std::fs::write(folder.0.join("Alice Coltrane.jpg"), b"not a picture").expect("written");
        std::fs::create_dir(folder.0.join("Pharoah Sanders.jpg")).expect("created");
        std::fs::create_dir(folder.0.join("more")).expect("created");
        std::fs::write(folder.0.join("more").join("Don Cherry.jpg"), JPEG).expect("written");
        let pictures = folder.read();
        assert_eq!(pictures.len(), 1);
        assert!(pictures.of("Sun Ra").is_some());
        assert!(pictures.of("Don Cherry").is_none());
    }

    #[test]
    fn a_picture_is_served_under_an_identifier_its_name_decides() {
        let folder = Folder::holding("identified", &["Sun Ra.jpg"]);
        let pictures = folder.read();
        let (id, artwork) = pictures.of("Sun Ra").expect("the picture");
        assert!(id.as_str().starts_with("pi-"), "{id}");
        assert_eq!(pictures.artwork(id), Some(artwork));
        assert_eq!(id, folder.read().of("sun ra").expect("the picture").0);
    }

    #[test]
    fn a_listing_tells_a_picture_arrived_or_changed_without_opening_one() {
        let folder = Folder::holding("listed", &["Sun Ra.jpg", "notes.txt"]);
        let read = folder.read();
        assert_eq!(
            Pictures::listing(&folder.0).expect("listed"),
            *read.listed(),
            "nothing moved"
        );
        assert_eq!(read.listed().len(), 1, "an image by its name");

        std::fs::write(folder.0.join("Alice Coltrane.jpg"), JPEG).expect("written");
        assert_ne!(
            Pictures::listing(&folder.0).expect("listed"),
            *read.listed()
        );

        let again = folder.read();
        std::fs::write(
            folder.0.join("Sun Ra.jpg"),
            [JPEG.as_slice(), &[0; 4]].concat(),
        )
        .expect("replaced");
        assert_ne!(
            Pictures::listing(&folder.0).expect("listed"),
            *again.listed()
        );
    }

    #[test]
    fn a_picture_already_described_is_not_opened_again() {
        let folder = Folder::holding("kept", &["Sun Ra.jpg", "Fela Kuti.jpg"]);
        let held = folder.read();
        let (again, opened) = Pictures::read_keeping(&folder.0, &held).expect("read");
        assert_eq!(opened, 0);
        assert_eq!(again, held);

        std::fs::write(folder.0.join("Alice Coltrane.jpg"), JPEG).expect("written");
        let (grown, opened) = Pictures::read_keeping(&folder.0, &held).expect("read");
        assert_eq!(opened, 1, "the one that arrived");
        assert_eq!(grown.len(), 3);
    }

    #[test]
    fn a_picture_replaced_under_its_name_is_opened_again() {
        let folder = Folder::holding("replaced", &["Sun Ra.jpg", "Fela Kuti.jpg"]);
        let held = folder.read();
        std::fs::write(
            folder.0.join("Sun Ra.jpg"),
            [JPEG.as_slice(), &[0; 4]].concat(),
        )
        .expect("replaced");
        let (_, opened) = Pictures::read_keeping(&folder.0, &held).expect("read");
        assert_eq!(opened, 1);
    }

    #[test]
    fn a_file_that_was_no_image_is_tried_again() {
        let folder = Folder::holding("tried", &["Sun Ra.jpg"]);
        std::fs::write(folder.0.join("Alice Coltrane.jpg"), b"not a picture").expect("written");
        let held = folder.read();
        let (_, opened) = Pictures::read_keeping(&folder.0, &held).expect("read");
        assert_eq!(opened, 1);
    }

    /// A folder renamed keeps its names, its sizes and its dates.
    #[test]
    fn pictures_read_from_a_folder_are_not_kept_for_the_one_it_became() {
        let before = Folder::holding("renamed-from", &["Sun Ra.jpg"]);
        let held = before.read();
        let after = Folder(before.0.with_extension("renamed"));
        let _ = std::fs::remove_dir_all(&after.0);
        std::fs::rename(&before.0, &after.0).expect("renamed");

        let (read, opened) = Pictures::read_keeping(&after.0, &held).expect("read");
        assert_eq!(opened, 1);
        let (_, artwork) = read.of("Sun Ra").expect("the picture");
        assert!(artwork.source.path().starts_with(&after.0));
    }

    #[test]
    fn a_folder_that_is_not_there_is_an_error_and_not_an_empty_one() {
        let nowhere = std::env::temp_dir().join("kantele-pictures-nowhere");
        assert!(Pictures::read(&nowhere).is_err());
    }
}
