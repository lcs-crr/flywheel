// Checks the app data that the desktop, the software centre and the compiled resource read. Each one carries the application ID from `flywheel::APP_ID`, so changing the ID in one place and not the others fails here.

use flywheel::{APP_ID, add_icon_theme_path, application, icon_resource_path, register_resources};
use gtk::gio::{self, prelude::ApplicationExt};

/// Reads a file from the repository's `data` folder.
fn data_file(name: &str) -> String {
    let path = format!("{}/../../data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

#[test]
fn desktop_entry_takes_its_icon_from_the_app_id() {
    let file = format!("{APP_ID}.desktop");
    let entry = data_file(&file);

    assert!(
        entry.lines().any(|line| line == format!("Icon={APP_ID}")),
        "{file} must set Icon={APP_ID}"
    );
}

#[test]
fn metainfo_names_the_app_id_and_its_desktop_entry() {
    let file = format!("{APP_ID}.metainfo.xml");
    let metainfo = data_file(&file);

    assert!(
        metainfo.contains(&format!("<id>{APP_ID}</id>")),
        "{file} must have <id>{APP_ID}</id>"
    );
    assert!(
        metainfo.contains(&format!(
            "<launchable type=\"desktop-id\">{APP_ID}.desktop</launchable>"
        )),
        "{file} must launch {APP_ID}.desktop"
    );
}

/// The text of the metainfo's `<url type="...">` element, if it has one.
fn metainfo_url<'a>(metainfo: &'a str, kind: &str) -> Option<&'a str> {
    let open = format!("<url type=\"{kind}\">");
    let start = metainfo.find(&open)? + open.len();
    let end = start + metainfo[start..].find("</url>")?;
    Some(&metainfo[start..end])
}

#[test]
fn metainfo_project_urls_are_https_and_not_placeholders() {
    let file = format!("{APP_ID}.metainfo.xml");
    let metainfo = data_file(&file);

    for kind in ["homepage", "bugtracker", "vcs-browser"] {
        let url = metainfo_url(&metainfo, kind)
            .unwrap_or_else(|| panic!("{file} must have a <url type=\"{kind}\">"));

        assert!(
            url.starts_with("https://"),
            "{file}: the {kind} URL {url} must be an https link"
        );
        assert!(
            !url.contains("example.invalid"),
            "{file}: the {kind} URL {url} is still a placeholder"
        );
    }
}

#[test]
fn compiled_resource_holds_both_app_icons() {
    register_resources();

    for name in [
        format!("scalable/apps/{APP_ID}.svg"),
        format!("symbolic/apps/{APP_ID}-symbolic.svg"),
    ] {
        let path = format!("{}/{name}", icon_resource_path());
        let bytes = gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE)
            .unwrap_or_else(|error| panic!("{path} is not in the resource: {error}"));

        assert!(
            String::from_utf8_lossy(&bytes).contains("<svg"),
            "{path} is not an SVG"
        );
    }
}

#[test]
fn application_is_unique_under_the_app_id() {
    let app = application();

    assert_eq!(app.application_id().as_deref(), Some(APP_ID));
    assert!(
        !app.flags().contains(gtk::gio::ApplicationFlags::NON_UNIQUE),
        "a second launch must reach the running instance, so the app must not be NON_UNIQUE"
    );
}

#[test]
fn icon_theme_finds_the_app_icons_by_name() {
    if let Err(error) = adw::init() {
        eprintln!(
            "skipping icon_theme_finds_the_app_icons_by_name: there is no display to look the icons up on ({error})"
        );
        return;
    }

    register_resources();
    add_icon_theme_path();

    let display = gtk::gdk::Display::default().expect("adw::init succeeded, so there is a display");
    let theme = gtk::IconTheme::for_display(&display);

    assert!(theme.has_icon(APP_ID), "the theme has no {APP_ID} icon");
    assert!(
        theme.has_icon(&format!("{APP_ID}-symbolic")),
        "the theme has no {APP_ID}-symbolic icon"
    );
}
