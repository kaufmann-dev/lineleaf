//! Drives the real app without a window. `LINELEAF_PICTURES=<folder>` saves what it looks like.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, Vec2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use lineleaf::app::App;
use lineleaf::settings::Store;

const SIZE: Vec2 = vec2(1280.0, 820.0);

struct Fixture {
    folder: tempfile::TempDir,
    _settings: tempfile::TempDir,
    harness: Harness<'static, App>,
}

fn fixture(file: &str) -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for name in ["sample.md", "table.jsonl"] {
        std::fs::copy(fixtures.join(name), folder.path().join(name)).unwrap();
    }
    let settings = tempfile::tempdir().unwrap();
    let store = Store::at(settings.path());
    let path = folder.path().join(file);
    let mut harness = Harness::builder()
        .with_size(SIZE)
        .wgpu()
        .build_eframe(move |cc| App::new(cc, vec![path], Some(store)).unwrap());
    settle(&mut harness);
    Fixture {
        folder,
        _settings: settings,
        harness,
    }
}

/// Steps until the pictures of the reader are rendered.
fn settle(harness: &mut Harness<'_, App>) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        harness.run_steps(4);
        if !harness.state().is_busy() || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    harness.run_steps(4);
}

/// Steps until `done` holds, for saves that happen in the background.
fn wait_for(harness: &mut Harness<'_, App>, what: &str, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(harness.state()) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        harness.step();
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn picture(harness: &mut Harness<'_, App>, name: &str) {
    if let Some(folder) = std::env::var_os("LINELEAF_PICTURES") {
        harness
            .render()
            .unwrap()
            .save(Path::new(&folder).join(format!("{name}.png")))
            .unwrap();
    }
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn markdown_is_read_and_edited_and_saved_as_you_type() {
    let mut fixture = fixture("sample.md");
    let harness = &mut fixture.harness;
    assert!(harness.query_all_by_label("Release notes").count() >= 1);
    harness.get_by_label("Read");
    assert!(harness.state().markdown().unwrap().document().outline.len() >= 5);
    picture(harness, "markdown-read");
    harness
        .state_mut()
        .markdown_mut()
        .unwrap()
        .scroll_to_heading("math");
    settle(harness);
    picture(harness, "markdown-math");
    harness
        .state_mut()
        .markdown_mut()
        .unwrap()
        .scroll_to_heading("diagram");
    settle(harness);
    picture(harness, "markdown-diagram");

    harness.get_by_label("Split").click();
    settle(harness);
    picture(harness, "markdown-split");

    harness.get_by_label("Edit").click();
    harness.run_steps(3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    harness.event(Event::Text("\nAdded in LineLeaf.\n".into()));
    harness.run_steps(2);
    let path = fixture.folder.path().join("sample.md");
    wait_for(harness, "the autosave", |app| {
        app.markdown().is_some_and(|view| !view.is_dirty())
    });
    let saved = read(path);
    assert!(
        saved.ends_with("Raw <b>HTML</b> stays text.\n\nAdded in LineLeaf.\n"),
        "{saved}"
    );
    picture(harness, "markdown-edit");
}

#[test]
fn table_edits_change_exactly_one_line() {
    let mut fixture = fixture("table.jsonl");
    let path = fixture.folder.path().join("table.jsonl");
    let before = read(path.clone());
    let harness = &mut fixture.harness;
    picture(harness, "table");

    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(1, "name");
    harness.run_steps(3);
    harness.event(Event::Text("Insurance 2027".into()));
    harness.run_steps(2);
    picture(harness, "table-editing");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    wait_for(harness, "the save", |app| {
        app.table().is_some_and(|table| !table.is_dirty())
    });
    let after = read(path.clone());
    let changed: Vec<(&str, &str)> = before
        .lines()
        .zip(after.lines())
        .filter(|(old, new)| old != new)
        .collect();
    assert_eq!(changed.len(), 1, "{after}");
    assert_eq!(
        changed[0].1,
        r#"{"name":"Insurance 2027","status":"open","amount":99.5,"due":"2027-01-31","tags":[],"paid":false}"#
    );
    assert_eq!(harness.state().table().unwrap().status_text(), "Saved");

    // Undo writes the original line back.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    wait_for(harness, "the undo", |app| {
        app.table().is_some_and(|table| !table.is_dirty())
    });
    assert_eq!(read(path), before);

    harness.state_mut().table_mut().unwrap().set_search("home");
    harness.run_steps(2);
    assert_eq!(harness.state().table().unwrap().visible_rows(), [2, 4]);
    picture(harness, "table-search");
}

#[test]
fn a_change_made_elsewhere_is_never_overwritten() {
    let mut fixture = fixture("table.jsonl");
    let path = fixture.folder.path().join("table.jsonl");
    let harness = &mut fixture.harness;
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "name");
    harness.run_steps(3);
    // Another program writes the file while the cell is being edited.
    harness.event(Event::Text("x".into()));
    harness.run_steps(2);
    let elsewhere = read(path.clone()).replace("Hosting", "Hosting elsewhere");
    std::fs::write(&path, &elsewhere).unwrap();
    harness.key_press(Key::Enter);
    wait_for(harness, "the conflict", |app| {
        app.table().is_some_and(|table| table.alert().is_some())
    });
    harness.run_steps(2);
    harness.get_by_label("Load current version");
    assert_eq!(read(path.clone()), elsewhere);
    picture(harness, "table-conflict");

    harness.get_by_label("Load current version").click();
    harness.run_steps(3);
    let table = harness.state().table().unwrap();
    assert!(table.alert().is_none());
    assert_eq!(
        table.document().cell(0, "name").unwrap().text,
        "Hosting elsewhere"
    );
}

#[test]
fn crlf_files_keep_their_line_endings() {
    let mut fixture = fixture("sample.md");
    let path = fixture.folder.path().join("crlf.md");
    let original = read(fixture.folder.path().join("sample.md")).replace('\n', "\r\n");
    std::fs::write(&path, &original).unwrap();
    let harness = &mut fixture.harness;
    harness.state_mut().open(path.clone());
    settle(harness);
    harness.get_by_label("Edit").click();
    harness.run_steps(3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    harness.event(Event::Text("Added.\n".into()));
    harness.run_steps(2);
    wait_for(harness, "the autosave", |app| {
        app.markdown()
            .is_some_and(|view| view.path() == path && !view.is_dirty())
    });
    assert_eq!(read(path), format!("{original}Added.\r\n"));
}
