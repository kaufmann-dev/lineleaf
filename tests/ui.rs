//! Drives the real app without a window. `LINELEAF_PICTURES=<folder>` saves what it looks like.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use lineleaf::app::App;
use lineleaf::files::Format;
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

#[test]
fn unsaved_changes_are_not_dropped_without_asking() {
    let mut fixture = fixture("table.jsonl");
    let table = fixture.folder.path().join("table.jsonl");
    let other = fixture.folder.path().join("sample.md");
    let harness = &mut fixture.harness;
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "name");
    harness.run_steps(3);
    harness.event(Event::Text("Mine".into()));
    harness.run_steps(2);
    std::fs::write(&table, "{\"name\":\"Elsewhere\"}\n").unwrap();
    harness.state_mut().open(other.clone());
    harness.run_steps(3);
    picture(harness, "unsaved");
    harness.get_by_label("Keep open").click();
    harness.run_steps(3);
    let kept = harness.state().table().unwrap();
    assert_eq!(kept.document().cell(0, "name").unwrap().text, "Mine");

    // Closing the window asks too.
    harness
        .input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    harness.step();
    let canceled = harness.output().viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::CancelClose);
    assert!(canceled);
    harness.run_steps(3);
    harness.get_by_label("Keep open").click();
    harness.run_steps(3);

    harness.state_mut().open(other.clone());
    harness.run_steps(3);
    harness.get_by_label("Discard changes").click();
    settle(harness);
    assert_eq!(harness.state().markdown().unwrap().path(), other);
    assert_eq!(read(table), "{\"name\":\"Elsewhere\"}\n");
}

#[test]
fn a_document_opens_at_its_top_or_at_the_linked_heading() {
    let mut fixture = fixture("sample.md");
    let long: String = (0..80)
        .map(|n| format!("## Part {n}\n\nText.\n\n"))
        .collect();
    let folder = fixture.folder.path().to_path_buf();
    std::fs::write(folder.join("long.md"), &long).unwrap();
    std::fs::write(folder.join("next.md"), &long).unwrap();
    std::fs::write(folder.join("link.md"), "[go](long.md#part-60)\n").unwrap();
    let harness = &mut fixture.harness;
    let current = |harness: &Harness<'_, App>| {
        let rows = harness.get_all_by_role(egui::accesskit::Role::Link);
        rows.filter(|row| row.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
            .filter_map(|row| row.accesskit_node().label())
            .collect::<Vec<_>>()
    };
    harness.state_mut().open(folder.join("long.md"));
    settle(harness);
    let view = harness.state_mut().markdown_mut().unwrap();
    view.scroll_to_heading("part-40");
    settle(harness);
    assert_eq!(current(harness), ["Part 40"]);
    harness.state_mut().open(folder.join("next.md"));
    settle(harness);
    assert_eq!(current(harness), ["Part 0"]);

    // The source beside the preview does not pull it away from the linked heading.
    harness.state_mut().open(folder.join("link.md"));
    settle(harness);
    harness.get_by_label("Split").click();
    settle(harness);
    harness.get_by_label("go").click();
    settle(harness);
    assert_eq!(current(harness), ["Part 60"]);
}

#[test]
fn the_parent_of_a_path_with_dots_is_the_real_parent() {
    let mut fixture = fixture("sample.md");
    let inner = fixture.folder.path().join("outer/inner");
    std::fs::create_dir_all(&inner).unwrap();
    let harness = &mut fixture.harness;
    harness.state_mut().open(inner.join(".."));
    harness.run_steps(3);
    harness.get_by_label("inner");
    harness.get_by_label("Parent folder").click();
    harness.run_steps(3);
    harness.get_by_label("outer");
}

#[test]
fn a_new_file_keeps_the_dots_in_its_name() {
    let mut fixture = fixture("sample.md");
    let folder = fixture.folder.path().to_path_buf();
    let app = fixture.harness.state_mut();
    app.create(folder.join("Release 0.2 notes"), Format::Markdown);
    app.create(folder.join("table.md"), Format::Jsonl);
    assert!(folder.join("Release 0.2 notes.md").exists());
    assert!(!folder.join("table.md.jsonl").exists());
}

#[test]
fn a_link_to_a_folder_lists_it() {
    let mut fixture = fixture("sample.md");
    let folder = fixture.folder.path().to_path_buf();
    std::fs::create_dir_all(folder.join("notes/inner")).unwrap();
    std::fs::write(folder.join("link.md"), "[go](notes)\n").unwrap();
    let harness = &mut fixture.harness;
    harness.state_mut().open(folder.join("link.md"));
    settle(harness);
    harness.get_by_label("go").click();
    harness.run_steps(4);
    harness.get_by_label("inner");
}

#[test]
fn undo_stays_within_the_open_document() {
    let mut fixture = fixture("sample.md");
    let path = fixture.folder.path().join("other.md");
    std::fs::write(&path, "Other\n").unwrap();
    let harness = &mut fixture.harness;
    harness.get_by_label("Edit").click();
    harness.run_steps(3);
    harness.event(Event::Text("Typed".into()));
    harness.run_steps(2);
    harness.state_mut().open(path);
    settle(harness);
    harness.get_by_label("Read").click();
    harness.run_steps(2);
    harness.get_by_label("Edit").click();
    harness.run_steps(3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(3);
    assert_eq!(harness.state().markdown().unwrap().text(), "Other\n");
}

#[test]
fn the_start_screen_offers_every_way_in() {
    let settings = tempfile::tempdir().unwrap();
    let store = Store::at(settings.path());
    let mut harness = Harness::builder()
        .with_size(SIZE)
        .wgpu()
        .build_eframe(move |cc| App::new(cc, Vec::new(), Some(store)).unwrap());
    harness.run_steps(4);
    for label in [
        "Open file…",
        "Open folder…",
        "New Markdown document…",
        "New JSONL table…",
    ] {
        harness.get_by_label(label);
    }
    picture(&mut harness, "start");
}

#[test]
fn table_menus_and_filters_keep_to_their_size() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;

    // The column menu is as wide as its longest entry, not the default area width.
    harness.get_by_label("name column menu").click();
    harness.run_steps(2);
    let item = harness.get_by_label("Delete column").rect();
    assert!(item.width() < 200.0, "{item:?}");
    picture(harness, "table-column-menu");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(harness.query_by_label("Delete column").is_none());

    // The filter fields stay inside the filter row, above the first row.
    harness.get_by_label("Filters").click();
    harness.run_steps(2);
    let head = harness
        .get_by_role_and_label(egui::accesskit::Role::ColumnHeader, "name")
        .rect();
    let row_top = head.top() + 34.0 + 32.0;
    for field in harness.get_all_by_role(egui::accesskit::Role::TextInput) {
        let rect = field.rect();
        if rect.top() > head.bottom() - 1.0 {
            assert!(rect.bottom() <= row_top - 2.0, "{rect:?} reaches {row_top}");
        }
    }
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "status");
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    picture(harness, "table-choice");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "due");
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    harness.run_steps(2);
    let day = harness.get_by_label("Next month").rect();
    assert!(day.right() < 900.0, "the calendar reaches {day:?}");
    picture(harness, "table-date");
}

#[test]
fn wrapped_rows_are_not_painted_again_and_again() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    harness.get_by_label("Wrap text").click();
    harness.run_steps(20);
    let output = &harness.output().viewport_output[&egui::ViewportId::ROOT];
    assert!(output.repaint_delay > Duration::from_millis(100));
}

#[test]
fn escape_cancels_and_tab_keeps_a_cell_edit() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "name");
    harness.run_steps(2);
    harness.event(Event::Text("Changed".into()));
    harness.run_steps(2);
    assert!(harness.state().table().unwrap().is_editing());
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    let table = harness.state().table().unwrap();
    assert!(!table.is_editing());
    assert_eq!(table.document().cell(0, "name").unwrap().text, "Hosting");

    // Tab keeps what was typed and moves on.
    harness.event(Event::Text("Web hosting".into()));
    harness.run_steps(2);
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    let table = harness.state().table().unwrap();
    assert!(!table.is_editing());
    assert_eq!(
        table.document().cell(0, "name").unwrap().text,
        "Web hosting"
    );
}

#[test]
fn shift_enter_adds_a_line_to_a_cell() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "name");
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.run_steps(2);
    harness.event(Event::Text("Berlin".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let table = harness.state().table().unwrap();
    assert_eq!(
        table.document().cell(0, "name").unwrap().text,
        "Hosting\nBerlin"
    );
}

#[test]
fn arrow_keys_choose_a_value_under_a_resting_pointer() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "status");
    harness.run_steps(2);
    let head = harness
        .get_by_role_and_label(egui::accesskit::Role::ColumnHeader, "status")
        .rect();
    harness.event(Event::PointerMoved(
        head.left_bottom() + egui::vec2(40.0, 14.0),
    ));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let table = harness.state().table().unwrap();
    assert_eq!(table.document().cell(0, "status").unwrap().text, "paid");
}

#[test]
fn arrow_keys_keep_the_keyboard_in_the_table() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "name");
    harness.run_steps(2);
    for key in [
        Key::ArrowDown,
        Key::ArrowDown,
        Key::ArrowRight,
        Key::ArrowLeft,
    ] {
        harness.key_press(key);
        harness.run_steps(2);
    }
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert!(harness.state().table().unwrap().is_editing());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.event(Event::Text("Changed".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let table = harness.state().table().unwrap();
    assert_eq!(table.document().cell(2, "name").unwrap().text, "Changed");
}

#[test]
fn a_cell_is_copied_right_after_the_click() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    let head = harness
        .get_by_role_and_label(egui::accesskit::Role::ColumnHeader, "name")
        .rect();
    let pos = egui::pos2(head.left() + 40.0, head.bottom() + 14.0);
    harness.event(Event::PointerMoved(pos));
    harness.step();
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    harness.event(Event::Copy);
    harness.step();
    let commands = &harness.output().platform_output.commands;
    assert!(
        commands.contains(&egui::OutputCommand::CopyText("Hosting".into())),
        "{commands:?}"
    );
}

#[test]
fn keys_do_not_change_a_row_that_the_search_hides() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    harness
        .state_mut()
        .table_mut()
        .unwrap()
        .select_cell(0, "name");
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(2);
    harness.event(Event::Text("home".into()));
    harness.run_steps(2);
    harness.get_by_label("name column menu").click();
    harness.run_steps(2);
    harness.get_by_label("Sort ascending").click();
    harness.run_steps(3);
    harness.key_press(Key::Delete);
    harness.run_steps(2);
    let table = harness.state().table().unwrap();
    assert_eq!(table.document().cell(0, "name").unwrap().text, "Hosting");
}

#[test]
fn ctrl_f_searches_and_escape_clears() {
    let mut fixture = fixture("table.jsonl");
    let harness = &mut fixture.harness;
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(2);
    harness.event(Event::Text("home".into()));
    harness.run_steps(2);
    assert_eq!(harness.state().table().unwrap().visible_rows(), [2, 4]);
    picture(harness, "table-search");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().table().unwrap().visible_rows().len(), 7);

    let path = fixture.folder.path().join("sample.md");
    let harness = &mut fixture.harness;
    harness.state_mut().open(path);
    settle(harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_steps(2);
    harness.event(Event::Text("table".into()));
    harness.run_steps(3);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    harness.get_by_label("Next match");
    picture(harness, "markdown-find");
    harness.get_by_label("Folder menu").click();
    harness.run_steps(2);
    harness.get_by_label("Show hidden files");
    picture(harness, "folder-menu");
}
