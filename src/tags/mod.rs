//! Reading what is on disk, and nothing else.

pub mod dsd;
pub mod id3v2;
pub mod vorbis;
pub mod windows_1252;

use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;
use std::time::Duration;

use lofty::config::{GlobalOptions, ParseOptions, apply_global_options};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::prelude::ItemKey;
use lofty::probe::Probe;

/// What one file says about itself, before any decision about identity or containment.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FileTags {
    pub title: Option<String>,
    /// The credited artists. `ARTISTS` when the tagger wrote it.
    pub artists: Vec<String>,
    pub album_artists: Vec<String>,
    /// The sort spelling of each artist.
    pub artist_sorts: Vec<String>,
    /// Positionally aligned with `album_artists` on the same terms.
    pub album_artist_sorts: Vec<String>,
    /// Positionally aligned with `composers` on the same terms.
    pub composer_sorts: Vec<String>,
    pub album: Option<String>,
    pub composers: Vec<String>,
    /// `TPE3` in ID3, `CONDUCTOR` in Vorbis. Served as a role rather than as an axis: a control
    /// point with a classical mode builds its own list from it.
    pub conductors: Vec<String>,
    pub genres: Vec<String>,
    pub date: Option<String>,
    pub track_number: Option<u32>,
    pub track_total: Option<u32>,
    pub disc_number: Option<u32>,
    pub disc_total: Option<u32>,
    pub disc_subtitle: Option<String>,
    /// The work this track belongs to, read here and indexed with the facets.
    pub work: Option<String>,
    pub movement_name: Option<String>,
    pub movement_number: Option<u32>,
    /// `GROUPING`, which shares the `TIT1` frame with the work in ID3 and is not the same field.
    pub grouping: Option<String>,
    /// The tagger's own statement that this release has no one artist.
    pub compilation: bool,
    /// Present on roughly one file in forty in a real library, so never depended upon.
    pub musicbrainz_release_id: Option<String>,
    /// The only identifier meaning "this track on this release", from `MUSICBRAINZ_RELEASETRACKID`.
    pub musicbrainz_release_track_id: Option<String>,
    /// Named `MUSICBRAINZ_TRACKID` on disk and holding the recording, which many releases share.
    pub musicbrainz_recording_id: Option<String>,
    /// Positionally aligned with `artists` when the tagger wrote both.
    pub musicbrainz_artist_ids: Vec<String>,
    /// Positionally aligned with `album_artists` on the same terms.
    pub musicbrainz_album_artist_ids: Vec<String>,
}

impl FileTags {
    /// A whitespace-only value is no value and takes the entries aligned with it. What remains is
    /// published trimmed and in NFC.
    pub fn tidied(mut self) -> Self {
        for field in [
            &mut self.title,
            &mut self.album,
            &mut self.date,
            &mut self.disc_subtitle,
            &mut self.work,
            &mut self.movement_name,
            &mut self.grouping,
        ] {
            if let Some(value) = field {
                cleaned(value);
            }
            if field.as_deref().is_some_and(str::is_empty) {
                *field = None;
            }
        }
        for list in [
            &mut self.artists,
            &mut self.album_artists,
            &mut self.artist_sorts,
            &mut self.album_artist_sorts,
            &mut self.composers,
            &mut self.composer_sorts,
            &mut self.conductors,
            &mut self.genres,
        ] {
            list.iter_mut().for_each(cleaned);
        }
        self.genres.retain(|genre| !genre.is_empty());
        drop_blank(
            &mut self.artists,
            &mut [&mut self.artist_sorts, &mut self.musicbrainz_artist_ids],
        );
        drop_blank(
            &mut self.album_artists,
            &mut [
                &mut self.album_artist_sorts,
                &mut self.musicbrainz_album_artist_ids,
            ],
        );
        drop_blank(&mut self.composers, &mut [&mut self.composer_sorts]);
        drop_blank(&mut self.conductors, &mut []);
        self
    }
}

fn cleaned(value: &mut String) {
    use unicode_normalization::UnicodeNormalization;
    if let Some(letters) = windows_1252::repaired(value) {
        *value = letters;
    }
    let trimmed = value.trim();
    if trimmed.len() != value.len() {
        *value = trimmed.to_owned();
    }
    if !unicode_normalization::is_nfc(value) {
        *value = value.nfc().collect();
    }
}

fn drop_blank(names: &mut Vec<String>, aligned: &mut [&mut Vec<String>]) {
    let mut at = 0;
    while at < names.len() {
        if names[at].trim().is_empty() {
            names.remove(at);
            for list in aligned.iter_mut() {
                if at < list.len() {
                    list.remove(at);
                }
            }
        } else {
            at += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AudioProperties {
    pub duration: Duration,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub bitrate_bps: Option<u32>,
}

#[derive(Debug, thiserror::Error)]
#[error("reading {path}")]
pub struct TagError {
    pub path: String,
    #[source]
    pub source: lofty::error::FileParseError,
}

/// Whether the first embedded picture is wanted. Reading it costs nothing once the file is
/// parsed; copying it does, and a folder image that has already won does not need it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    Wanted,
    Skipped,
}

/// Reads one file's tags and audio properties.
pub fn read(path: &Path) -> Result<(FileTags, AudioProperties), TagError> {
    let (tags, properties, _) = read_keeping(path, Cover::Skipped)?;
    Ok((tags, properties))
}

/// The same, keeping the first embedded picture. The file is parsed once either way: opening it
/// again to reach the picture costs a second parse of every tag in it.
pub fn read_keeping(
    path: &Path,
    cover: Cover,
) -> Result<(FileTags, AudioProperties, Option<Vec<u8>>), TagError> {
    let (tags, properties, picture) = read_as_written(path, cover)?;
    Ok((tags.tidied(), properties, picture))
}

/// The file is opened once: the DSD sniff, the tag parse and the comment block all read from it.
fn read_as_written(
    path: &Path,
    cover: Cover,
) -> Result<(FileTags, AudioProperties, Option<Vec<u8>>), TagError> {
    let wanted = |tagged: &lofty::file::TaggedFile| match cover {
        Cover::Wanted => first_picture(tagged),
        Cover::Skipped => None,
    };
    let mut file = File::open(path).map_err(|source| refusal(path, source.into()))?;
    if let Some(dsd) = dsd::read_from(&mut file) {
        let tags = dsd.tagged.as_ref().map(tags_of).unwrap_or_default();
        let picture = dsd.tagged.as_ref().and_then(wanted);
        return Ok((tags, dsd.properties, picture));
    }
    // A picture nobody is going to look at is a megabyte read and decoded per file.
    let options = ParseOptions::new().read_cover_art(cover == Cover::Wanted);
    match probe(&mut file, path, options) {
        Ok(tagged) => Ok((
            tags_from(&mut file, &tagged),
            properties_of(&tagged),
            wanted(&tagged),
        )),
        Err(refused) => read_again(&mut file, path, refused, options, &wanted),
    }
}

/// The first picture a file carries, whichever tag holds it.
fn first_picture(tagged: &lofty::file::TaggedFile) -> Option<Vec<u8>> {
    containers(tagged)
        .into_iter()
        .find_map(|tag| tag.pictures().first())
        .map(|picture| picture.data().to_vec())
}

/// Every tag the file carries, the format's own first. A file tagged twice over the years, ID3v2
/// and APEv2 in an MP3 or an id3 chunk and LIST/INFO in a WAV, keeps what only the other holds.
fn containers(tagged: &lofty::file::TaggedFile) -> Vec<&lofty::tag::Tag> {
    let primary = tagged.primary_tag();
    let mut tags: Vec<&lofty::tag::Tag> = tagged.tags().iter().collect();
    tags.sort_by_key(|tag| !primary.is_some_and(|first| std::ptr::eq(*tag, first)));
    tags
}

/// One file's tags, with the ones the tag crate discards read from the container. `GROUP` names
/// the run a track belongs to, beside the `GROUPING` the crate reads.
fn tags_from(file: &mut File, tagged: &lofty::file::TaggedFile) -> FileTags {
    let mut tags = tags_of(tagged);
    let wanted =
        tags.composer_sorts.is_empty() || tags.grouping.is_none() || tags.album_artists.len() > 1;
    if wanted
        && tagged.file_type() == lofty::file::FileType::Flac
        && let Some(block) = vorbis::block(file)
    {
        if tags.composer_sorts.is_empty() {
            tags.composer_sorts = vorbis::values(&block, "COMPOSERSORT");
        }
        if tags.grouping.is_none() {
            tags.grouping = vorbis::values(&block, "GROUP").into_iter().next();
        }
        // lofty reads `ALBUM ARTIST`, an older tagger's key, as more of `ALBUMARTIST`.
        if tags.album_artists.len() > 1 && vorbis::values(&block, "ALBUMARTISTS").is_empty() {
            let named = vorbis::values(&block, "ALBUMARTIST");
            if !named.is_empty() {
                tags.album_artists = named;
            }
        }
    }
    tags
}

/// What goes wrong on a real library, and the file is worth serving after any of it.
fn read_again(
    file: &mut File,
    path: &Path,
    refused: TagError,
    options: ParseOptions,
    wanted: &dyn Fn(&lofty::file::TaggedFile) -> Option<Vec<u8>>,
) -> Result<(FileTags, AudioProperties, Option<Vec<u8>>), TagError> {
    if let Ok(tagged) = probe_sniffed(file, path, options) {
        tracing::warn!(
            path = %path.display(),
            found = ?tagged.file_type(),
            "the extension does not match the bytes; read as the format they say"
        );
        return Ok((
            tags_from(file, &tagged),
            properties_of(&tagged),
            wanted(&tagged),
        ));
    }
    let mut skipping = options;
    skipping.read_cover_art(false);
    if let Ok(tagged) = roomier(|| probe(file, path, skipping)) {
        tracing::warn!(
            path = %path.display(),
            cause = %causes(&refused),
            "a tag larger than lofty reads at once; read again without its picture"
        );
        return Ok((tags_from(file, &tagged), properties_of(&tagged), None));
    }
    if let Some(tagged) = salvaged(file, path, options) {
        tracing::warn!(
            path = %path.display(),
            cause = %causes(&refused),
            "an ID3v2 frame will not parse; the rest of the tag is read without it"
        );
        return Ok((
            tags_from(file, &tagged),
            properties_of(&tagged),
            wanted(&tagged),
        ));
    }
    tracing::warn!(
        path = %path.display(),
        cause = %causes(&refused),
        "tags will not parse; serving the file without them"
    );
    let tagged = probe(file, path, ParseOptions::new().read_tags(false))?;
    Ok((FileTags::default(), properties_of(&tagged), None))
}

/// lofty refuses any one allocation above 16 MiB, and an M4A is read `ilst` whole, cover included.
const ROOMIER: usize = 64 * 1024 * 1024;

/// The limit is lofty's per thread, and is put back however the read ends.
fn roomier<T>(read: impl FnOnce() -> T) -> T {
    struct Restored;
    impl Drop for Restored {
        fn drop(&mut self) {
            apply_global_options(GlobalOptions::new());
        }
    }
    apply_global_options(GlobalOptions::new().allocation_limit(ROOMIER));
    let _restored = Restored;
    read()
}

fn salvaged(
    file: &mut File,
    path: &Path,
    options: ParseOptions,
) -> Option<lofty::file::TaggedFile> {
    let heading = id3v2::heading(file).ok()??;
    let spliced = id3v2::salvaged(file, heading, |tag| id3v2_parses(tag, options)).ok()?;
    probe_from(spliced, path, options).ok()
}

/// Whether lofty reads this tag, put in front of two frames of silence.
fn id3v2_parses(tag: &[u8], options: ParseOptions) -> bool {
    let mut silence = [0xFF, 0xFB, 0x90, 0x00].to_vec();
    silence.resize(417, 0);
    let file = [tag, &silence, &silence].concat();
    Probe::new(Cursor::new(file))
        .set_file_type(lofty::file::FileType::Mpeg)
        .options(options)
        .read()
        .is_ok()
}

/// A parse of the open file as the format its name says, from its first byte. Buffered, as
/// `Probe::open` buffers, or every read the parser makes is a system call.
fn probe(
    file: &mut File,
    path: &Path,
    options: ParseOptions,
) -> Result<lofty::file::TaggedFile, TagError> {
    let heading = id3v2::heading(file).map_err(|source| refusal(path, source.into()))?;
    if let Some(heading) = heading
        && let Some(first) =
            id3v2::first_only(file, heading).map_err(|source| refusal(path, source.into()))?
    {
        tracing::debug!(path = %path.display(), tags = heading.count, "ID3v2 tags stacked; the first is read");
        return probe_from(first, path, options);
    }
    rewound(file, path)?;
    probe_from(file, path, options)
}

fn probe_from<R: Read + Seek>(
    reader: R,
    path: &Path,
    options: ParseOptions,
) -> Result<lofty::file::TaggedFile, TagError> {
    let mut probe = Probe::new(BufReader::new(reader)).options(options);
    if let Some(kind) = lofty::file::FileType::from_path(path) {
        probe = probe.set_file_type(kind);
    }
    probe.read().map_err(|source| refusal(path, source))
}

/// The same read with the format taken from the first bytes rather than from the name.
fn probe_sniffed(
    file: &mut File,
    path: &Path,
    options: ParseOptions,
) -> Result<lofty::file::TaggedFile, TagError> {
    rewound(file, path)?;
    let probe = Probe::new(BufReader::new(file))
        .options(options)
        .guess_file_type()
        .map_err(|source| refusal(path, lofty::error::FileParseError::from(source)))?;
    probe.read().map_err(|source| refusal(path, source))
}

fn rewound(file: &mut File, path: &Path) -> Result<(), TagError> {
    file.seek(std::io::SeekFrom::Start(0))
        .map(|_| ())
        .map_err(|source| refusal(path, source.into()))
}

fn refusal(path: &Path, source: lofty::error::FileParseError) -> TagError {
    TagError {
        path: path.display().to_string(),
        source,
    }
}

fn causes(error: &dyn std::error::Error) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();
    while let Some(inner) = source {
        parts.push(inner.to_string());
        source = inner.source();
    }
    parts.join(": ")
}

fn properties_of(tagged: &lofty::file::TaggedFile) -> AudioProperties {
    let p = tagged.properties();
    AudioProperties {
        duration: p.duration(),
        sample_rate: p.sample_rate(),
        bit_depth: p.bit_depth(),
        channels: p.channels(),
        bitrate_bps: p.audio_bitrate().and_then(|kbps| kbps.checked_mul(1000)),
    }
}

fn tags_of(tagged: &lofty::file::TaggedFile) -> FileTags {
    let tags = containers(tagged);
    if tags.is_empty() {
        return FileTags::default();
    }

    // Field by field, the first container that says anything is believed.
    let many = |key: ItemKey| -> Vec<String> {
        tags.iter()
            .map(|tag| once_each(tag.get_strings(key)))
            .find(|values| !values.is_empty())
            .unwrap_or_default()
    };
    let one = |key: ItemKey| -> Option<String> {
        tags.iter()
            .find_map(|tag| tag.get_string(key).map(str::to_owned))
    };

    FileTags {
        title: one(ItemKey::TrackTitle),
        artists: credited(&many(ItemKey::TrackArtists), &many(ItemKey::TrackArtist)),
        album_artists: credited(&many(ItemKey::AlbumArtists), &many(ItemKey::AlbumArtist)),
        artist_sorts: many(ItemKey::TrackArtistSortOrder),
        album_artist_sorts: many(ItemKey::AlbumArtistSortOrder),
        composer_sorts: many(ItemKey::ComposerSortOrder),
        album: one(ItemKey::AlbumTitle),
        composers: many(ItemKey::Composer),
        conductors: many(ItemKey::Conductor),
        genres: tags
            .iter()
            .map(|tag| genres_in(tag))
            .find(|values| !values.is_empty())
            .unwrap_or_default(),
        date: one(ItemKey::RecordingDate).or_else(|| one(ItemKey::Year)),
        track_number: one(ItemKey::TrackNumber).and_then(|v| leading_number(&v)),
        track_total: one(ItemKey::TrackTotal).and_then(|v| leading_number(&v)),
        disc_number: one(ItemKey::DiscNumber).and_then(|v| leading_number(&v)),
        disc_total: one(ItemKey::DiscTotal).and_then(|v| leading_number(&v)),
        disc_subtitle: one(ItemKey::SetSubtitle),
        work: one(ItemKey::Work),
        movement_name: one(ItemKey::Movement),
        movement_number: one(ItemKey::MovementNumber).and_then(|v| leading_number(&v)),
        grouping: one(ItemKey::ContentGroup),
        compilation: flag(one(ItemKey::FlagCompilation)),
        musicbrainz_release_id: one(ItemKey::MusicBrainzReleaseId).map(canonical),
        musicbrainz_release_track_id: one(ItemKey::MusicBrainzTrackId).map(canonical),
        musicbrainz_recording_id: one(ItemKey::MusicBrainzRecordingId).map(canonical),
        musicbrainz_artist_ids: many(ItemKey::MusicBrainzArtistId)
            .into_iter()
            .map(canonical)
            .collect(),
        musicbrainz_album_artist_ids: many(ItemKey::MusicBrainzReleaseArtistId)
            .into_iter()
            .map(canonical)
            .collect(),
    }
}

/// How lofty names genre number 78, which taggers write `Rock & Roll`.
const LOFTY_GENRE_78: &str = "Rock \u{2019}n\u{2019} Roll";

/// ID3v1 gives the genre one byte, and an encoder nobody asked leaves it at 0, Blues, or 12, Other.
fn genres_in(tag: &lofty::tag::Tag) -> Vec<String> {
    let mut genres = once_each(tag.get_strings(ItemKey::Genre).map(|genre| match genre {
        LOFTY_GENRE_78 => "Rock & Roll",
        other => other,
    }));
    if tag.tag_type() == lofty::tag::TagType::Id3v1 {
        genres.retain(|genre| genre != "Blues" && genre != "Other");
    }
    genres
}

/// The values of one tag, with an exact repeat kept once.
fn once_each<'a>(values: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for value in values {
        if !kept.iter().any(|seen| seen == value) {
            kept.push(value.to_owned());
        }
    }
    kept
}

/// The list a tagger meant. `ARTISTS` and `ALBUMARTISTS` hold one value per person.
fn credited(split: &[String], joined: &[String]) -> Vec<String> {
    if split.is_empty() {
        return joined.to_vec();
    }
    split.to_vec()
}

/// An identifier in the one spelling it has.
fn canonical(value: String) -> String {
    value.to_ascii_lowercase()
}

/// A boolean tag, which taggers write as `1`, `true` or `yes` and rarely as anything else.
fn flag(value: Option<String>) -> bool {
    value.is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        )
    })
}

fn leading_number(value: &str) -> Option<u32> {
    let digits: String = value
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_value_is_no_value_and_takes_its_aligned_entries_with_it() {
        let tags = FileTags {
            title: Some("  ".to_owned()),
            album: Some(String::new()),
            artists: vec![String::new(), "Sierra Maestra".to_owned()],
            artist_sorts: vec!["ignored".to_owned(), "Maestra, Sierra".to_owned()],
            musicbrainz_artist_ids: vec!["mbid-of-nobody".to_owned()],
            composers: vec!["Coltrane".to_owned(), " ".to_owned()],
            composer_sorts: vec!["Coltrane, John".to_owned(), "Nobody".to_owned()],
            genres: vec!["".to_owned(), "Son".to_owned()],
            work: Some("Kind of Blue".to_owned()),
            ..FileTags::default()
        }
        .tidied();
        assert_eq!(tags.title, None);
        assert_eq!(tags.album, None);
        assert_eq!(tags.artists, vec!["Sierra Maestra".to_owned()]);
        assert_eq!(tags.artist_sorts, vec!["Maestra, Sierra".to_owned()]);
        assert!(tags.musicbrainz_artist_ids.is_empty());
        assert_eq!(tags.composers, vec!["Coltrane".to_owned()]);
        assert_eq!(tags.composer_sorts, vec!["Coltrane, John".to_owned()]);
        assert_eq!(tags.genres, vec!["Son".to_owned()]);
        assert_eq!(tags.work.as_deref(), Some("Kind of Blue"));
    }

    #[test]
    fn the_spaces_around_a_value_are_not_part_of_it() {
        let tags = FileTags {
            title: Some("It Had To Be You              ".to_owned()),
            album: Some(" Double Trouble ".to_owned()),
            artists: vec!["Tricky ".to_owned()],
            album_artists: vec!["P-Square ".to_owned()],
            composers: vec![" Poté".to_owned()],
            genres: vec![" Reggae".to_owned()],
            ..FileTags::default()
        }
        .tidied();
        assert_eq!(tags.title.as_deref(), Some("It Had To Be You"));
        assert_eq!(tags.album.as_deref(), Some("Double Trouble"));
        assert_eq!(tags.artists, ["Tricky"]);
        assert_eq!(tags.album_artists, ["P-Square"]);
        assert_eq!(tags.composers, ["Poté"]);
        assert_eq!(tags.genres, ["Reggae"]);
    }

    #[test]
    fn a_windows_1252_letter_read_as_a_latin_1_control_is_the_letter_again() {
        let tags = FileTags {
            artists: vec!["Libor Pe\u{9a}ek".to_owned()],
            album: Some("Àëåêñàíäð Íóæäèí \u{96} FMCAFE".to_owned()),
            composers: vec!["juan carlos \u{91}chongo\u{92} puello".to_owned()],
            ..FileTags::default()
        }
        .tidied();
        assert_eq!(tags.artists, ["Libor Pešek"]);
        assert_eq!(tags.album.as_deref(), Some("Àëåêñàíäð Íóæäèí – FMCAFE"));
        assert_eq!(tags.composers, ["juan carlos ‘chongo’ puello"]);
    }

    #[test]
    fn a_decomposed_spelling_is_published_composed_in_every_text_field() {
        let tags = FileTags {
            title: Some("Jo\u{301}ga".to_owned()),
            album: Some("Homogenic".to_owned()),
            artists: vec!["Bjo\u{308}rk".to_owned()],
            genres: vec!["E\u{301}lectronique".to_owned()],
            ..FileTags::default()
        }
        .tidied();
        assert_eq!(tags.title.as_deref(), Some("Jóga"));
        assert_eq!(tags.artists, vec!["Björk".to_owned()]);
        assert_eq!(tags.genres, vec!["Électronique".to_owned()]);
        assert_eq!(tags.album.as_deref(), Some("Homogenic"));
    }

    #[test]
    fn a_tag_listing_one_value_twice_says_it_once() {
        assert_eq!(
            once_each(["Gotan Project", "Gotan Project"].into_iter()),
            ["Gotan Project"]
        );
        assert_eq!(
            once_each(["Simon", "Garfunkel", "Simon"].into_iter()),
            ["Simon", "Garfunkel"],
            "a repeat is dropped where it sits, and the order the tagger wrote is kept"
        );
        assert_eq!(
            once_each(["Bob Marley", "bob marley"].into_iter()),
            ["Bob Marley", "bob marley"],
            "two spellings are two spellings here and are merged by the axis, not by this"
        );
    }

    #[test]
    fn the_tag_a_tagger_already_split_is_the_one_that_is_read() {
        let split = vec!["Simon".to_owned(), "Garfunkel".to_owned()];
        let joined = vec!["Simon & Garfunkel".to_owned()];
        assert_eq!(credited(&split, &joined), split);
        assert_eq!(credited(&[], &joined), joined);
        assert!(credited(&[], &[]).is_empty());
    }

    #[test]
    fn an_identifier_is_held_in_one_case_so_it_keys_one_identity() {
        let upper = "C2B3D0F1-4A5E-4B6C-8D9E-0F1A2B3C4D5E";
        assert_eq!(canonical(upper.to_owned()), upper.to_ascii_lowercase());
        assert_eq!(
            canonical("Unknown".to_owned()),
            "unknown",
            "a placeholder still reaches the shape check that refuses it"
        );
    }

    #[test]
    fn a_compilation_flag_is_read_in_the_shapes_taggers_write() {
        for value in ["1", "true", "TRUE", "yes", " 1 "] {
            assert!(flag(Some(value.to_owned())), "{value}");
        }
        for value in ["0", "false", "no", "", "  "] {
            assert!(!flag(Some(value.to_owned())), "{value}");
        }
        assert!(!flag(None));
    }

    #[test]
    fn track_numbers_arrive_in_several_shapes() {
        assert_eq!(leading_number("4"), Some(4));
        assert_eq!(leading_number("04"), Some(4));
        assert_eq!(leading_number("4/12"), Some(4));
        assert_eq!(leading_number(" 7 "), Some(7));
        assert_eq!(leading_number("A4"), None);
        assert_eq!(leading_number(""), None);
    }
}
