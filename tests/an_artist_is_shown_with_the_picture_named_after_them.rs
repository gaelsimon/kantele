//! A folder of pictures named after artists, published on the entries a control point lists them by.

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use kantele::index::{Library, ScanOptions, Store};
use kantele::server::{self, Server};
use kantele::service::{self, Indexing, Pass};
use kantele::upnp::client::Profiles;
use kantele::upnp::description::DeviceIdentity;
use tower::ServiceExt;

mod fixtures;
use fixtures::Tree;

const ARTIST_CLASS: &str = "object.container.person.musicArtist";

/// Two artists with an album each, and a picture of the first one only.
fn pictured(name: &str) -> (Tree, Tree) {
    let music = Tree::new(name);
    for (folder, artist, album) in [
        ("Sierra", "Sierra Maestra", "Dundunbanza"),
        ("Orchestra", "Orchestra Baobab", "Pirates Choice"),
    ] {
        std::fs::create_dir_all(music.path(folder)).expect("creating the album folder");
        std::fs::write(
            music.path(folder).join("01.flac"),
            fixtures::flac(
                &[("ALBUM", album), ("TITLE", "One"), ("ARTIST", artist)],
                false,
            ),
        )
        .expect("writing a flac");
    }
    let pictures = Tree::new(&format!("{name}-pictures"));
    std::fs::write(pictures.path("sierra maestra.jpg"), fixtures::jpeg())
        .expect("writing a picture");
    (music, pictures)
}

fn serving(music: &Tree, pictures: Option<&Tree>) -> Server {
    let options = ScanOptions {
        artist_pictures: pictures.map(|tree| tree.0.clone()),
        ..ScanOptions::default()
    };
    let library = Library::scan_with(&music.0, &options).expect("scanning");
    Server::new(
        library,
        kantele::browse::Settings::default(),
        DeviceIdentity {
            friendly_name: "Kantele Test".to_owned(),
            udn: "3d5d1cbe-8f2a-4d1e-9a9c-7c2f0a1b2c3d".to_owned(),
            icon: Default::default(),
        },
        Profiles::default(),
    )
}

async fn ask(server: &Server, request: Request<Body>) -> Response {
    server::router(server)
        .oneshot(request)
        .await
        .expect("the router answers")
}

/// The DIDL a control action answers with, which travels escaped inside the envelope.
async fn didl(server: &Server, action: &str, arguments: &str) -> String {
    let body = format!(
        r#"<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
<s:Body><u:{action} xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1">{arguments}</u:{action}>
</s:Body></s:Envelope>"#
    );
    let request = Request::builder()
        .method(Method::POST)
        .uri("/control/ContentDirectory")
        .header(
            "SOAPAction",
            format!("\"urn:schemas-upnp-org:service:ContentDirectory:1#{action}\""),
        )
        .header(header::HOST, "192.0.2.1:8200")
        .body(Body::from(body))
        .expect("a request");
    let response = ask(server, request).await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("a body");
    String::from_utf8_lossy(&bytes)
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

async fn children(server: &Server, object: &str) -> String {
    didl(
        server,
        "Browse",
        &format!(
            "<ObjectID>{object}</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag>\
             <Filter>*</Filter><StartingIndex>0</StartingIndex><RequestedCount>0</RequestedCount>\
             <SortCriteria></SortCriteria>"
        ),
    )
    .await
}

async fn alone(server: &Server, object: &str) -> String {
    didl(
        server,
        "Browse",
        &format!(
            "<ObjectID>{object}</ObjectID><BrowseFlag>BrowseMetadata</BrowseFlag>\
             <Filter>*</Filter><StartingIndex>0</StartingIndex><RequestedCount>0</RequestedCount>\
             <SortCriteria></SortCriteria>"
        ),
    )
    .await
}

/// The whole entry a listing gives under a title.
fn entry<'a>(listing: &'a str, title: &str) -> &'a str {
    let titled = format!("<dc:title>{title}</dc:title>");
    let at = listing
        .find(&titled)
        .unwrap_or_else(|| panic!("{title} is not in {listing}"));
    let start = listing[..at].rfind("<container ").expect("a container");
    let end = at + listing[at..].find("</container>").expect("its end");
    &listing[start..end]
}

fn id_of(entry: &str) -> &str {
    let (_, after) = entry.split_once("id=\"").expect("an identifier");
    &after[..after.find('"').expect("a closing quote")]
}

/// The path of the picture an entry carries, if it carries one.
fn picture_of(entry: &str) -> Option<&str> {
    let (_, after) = entry.split_once("<upnp:albumArtURI")?;
    let (_, after) = after.split_once('>')?;
    let address = &after[..after.find('<')?];
    address.strip_prefix("http://192.0.2.1:8200")
}

/// The listing of a menu the root offers under a title, down the tag view where there is one.
async fn menu(server: &Server, title: &str) -> String {
    let mut listing = children(server, "0").await;
    if !listing.contains(&format!("<dc:title>{title}</dc:title>")) {
        let by_tags = id_of(entry(&listing, "By tags")).to_owned();
        listing = children(server, &by_tags).await;
    }
    let id = id_of(entry(&listing, title)).to_owned();
    children(server, &id).await
}

#[tokio::test]
async fn the_artist_menu_shows_an_artist_with_the_picture_named_after_them() {
    let (music, pictures) = pictured("artist-picture-menu");
    let server = serving(&music, Some(&pictures));

    let artists = menu(&server, "Artists").await;

    let pictured = entry(&artists, "Sierra Maestra");
    assert!(pictured.contains(ARTIST_CLASS), "{pictured}");
    assert!(
        picture_of(pictured).is_some_and(|path| path.starts_with("/art/pi-")),
        "{pictured}"
    );
    assert_eq!(
        picture_of(entry(&artists, "Orchestra Baobab")),
        None,
        "nobody put a picture of this one in the folder"
    );
}

#[tokio::test]
async fn the_picture_is_served_at_the_address_the_entry_gives() {
    let (music, pictures) = pictured("artist-picture-served");
    let server = serving(&music, Some(&pictures));
    let artists = menu(&server, "Artists").await;
    let path = picture_of(entry(&artists, "Sierra Maestra")).expect("a picture");

    let request = Request::builder()
        .uri(path)
        .body(Body::empty())
        .expect("a request");
    let response = ask(&server, request).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/jpeg")
    );
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("a body");
    assert_eq!(bytes.to_vec(), fixtures::jpeg());
}

#[tokio::test]
async fn every_listing_of_artists_carries_the_picture() {
    let (music, pictures) = pictured("artist-picture-everywhere");
    let server = serving(&music, Some(&pictures));

    let track_artists = menu(&server, "Track artists").await;
    assert!(
        picture_of(entry(&track_artists, "Sierra Maestra")).is_some(),
        "{track_artists}"
    );

    let flat = children(&server, "artists").await;
    assert!(
        picture_of(entry(&flat, "Sierra Maestra")).is_some(),
        "{flat}"
    );

    let found = didl(
        &server,
        "Search",
        &format!(
            "<ContainerID>0</ContainerID><SearchCriteria>upnp:class derivedfrom \
             &quot;{ARTIST_CLASS}&quot;</SearchCriteria><Filter>*</Filter>\
             <StartingIndex>0</StartingIndex><RequestedCount>0</RequestedCount>\
             <SortCriteria></SortCriteria>"
        ),
    )
    .await;
    assert!(
        picture_of(entry(&found, "Sierra Maestra")).is_some(),
        "{found}"
    );
}

#[tokio::test]
async fn an_artist_asked_about_alone_carries_the_picture_its_listing_shows() {
    let (music, pictures) = pictured("artist-picture-alone");
    let server = serving(&music, Some(&pictures));

    for listing in [
        menu(&server, "Artists").await,
        children(&server, "artists").await,
    ] {
        let listed = entry(&listing, "Sierra Maestra");
        let described = alone(&server, id_of(listed)).await;
        assert_eq!(
            picture_of(entry(&described, "Sierra Maestra")),
            picture_of(listed),
            "{described}"
        );
        assert!(picture_of(listed).is_some(), "{listing}");
    }
}

#[tokio::test]
async fn a_server_told_of_no_folder_gives_no_artist_a_picture() {
    let (music, _pictures) = pictured("artist-picture-unset");
    let server = serving(&music, None);

    let artists = menu(&server, "Artists").await;

    assert_eq!(picture_of(entry(&artists, "Sierra Maestra")), None);
}

#[tokio::test]
async fn a_folder_that_is_not_there_costs_the_library_nothing_but_the_pictures() {
    let (music, pictures) = pictured("artist-picture-missing");
    std::fs::remove_dir_all(&pictures.0).expect("removing the folder");
    let server = serving(&music, Some(&pictures));

    let artists = menu(&server, "Artists").await;

    assert_eq!(picture_of(entry(&artists, "Sierra Maestra")), None);
    assert!(artists.contains("Orchestra Baobab"), "{artists}");
}

#[test]
fn a_start_from_what_the_store_remembers_shows_the_pictures_before_any_walk() {
    let (music, pictures) = pictured("artist-picture-remembered");
    let indexing = Indexing {
        options: ScanOptions {
            artist_pictures: Some(pictures.0.clone()),
            ..ScanOptions::default()
        },
        ..Indexing::of(&music.0)
    };
    let mut store = Some(Store::in_memory().expect("a store"));
    service::index(&indexing, &mut store, Pass::Whole).expect("a pass");

    let remembered = service::remembered(&indexing, &mut store).expect("the store answers");

    assert!(remembered.artist_picture("Sierra Maestra").is_some());
}

/// The file is swapped for no image at all under the same size and date: a start that opened it
/// again would lose the picture.
#[test]
fn a_start_opens_no_picture_the_store_describes_as_the_folder_lists_it() {
    let (music, pictures) = pictured("artist-picture-not-reopened");
    let indexing = Indexing {
        options: ScanOptions {
            artist_pictures: Some(pictures.0.clone()),
            ..ScanOptions::default()
        },
        ..Indexing::of(&music.0)
    };
    let mut store = Some(Store::in_memory().expect("a store"));
    service::index(&indexing, &mut store, Pass::Whole).expect("a pass");
    let picture = pictures.path("sierra maestra.jpg");
    let before = std::fs::metadata(&picture).expect("the picture");
    std::fs::write(&picture, vec![0; before.len() as usize]).expect("swapped");
    std::fs::File::options()
        .write(true)
        .open(&picture)
        .and_then(|file| file.set_modified(before.modified()?))
        .expect("dated as before");

    let remembered = service::remembered(&indexing, &mut store).expect("the store answers");

    assert!(remembered.artist_picture("Sierra Maestra").is_some());
}
