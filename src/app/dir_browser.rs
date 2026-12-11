//! Browse folders from the keyboard and `cd` the focused terminal into one.
//! The shortcut (Ctrl+Space) opens a popover at the terminal's own folder;
//! typing filters its subfolders, Enter or → opens one, ← or Backspace (on
//! an empty filter) goes back up, and the shortcut again `cd`s into
//! whichever folder is shown and closes the popover. Escape cancels.

use super::*;

#[derive(Clone)]
enum Row {
    Up,
    Dir { name: String, path: PathBuf },
}

pub(super) struct Browser {
    popover: gtk::Popover,
    // Visible to the rest of `app` (not just this module) so tests can
    // drive the popover the way a user would.
    pub(super) entry: gtk::SearchEntry,
    pub(super) list: gtk::ListBox,
    view: gtk::ScrolledWindow,
    pub(super) path_label: gtk::Label,
    pub(super) dir: RefCell<PathBuf>,
    /// Every row of `dir`, before filtering.
    entries: RefCell<Vec<Row>>,
    /// Indices into `entries` shown now, in list order.
    pub(super) shown: RefCell<Vec<usize>>,
    terminal: TermView,
}

/// Opens the browser, or (it's already open) `cd`s into the folder it is
/// showing and closes it.
pub(super) fn toggle(state: &App) {
    if state.dir_browser.borrow().is_some() {
        confirm(state);
        return;
    }
    let Some(tab) = focused_tab(state) else {
        return;
    };
    open(state, &tab);
}

fn focused_tab(state: &App) -> Option<Rc<Tab>> {
    let pane = current_pane(state)?;
    let panes = state.panes.borrow();
    panes.get(&pane)?.current()
}

fn confirm(state: &App) {
    let Some(browser) = state.dir_browser.borrow_mut().take() else {
        return;
    };
    let dir = browser.dir.borrow().clone();
    browser
        .terminal
        .type_input(&Input::Text(format!("cd {}", shell_quote(&dir))));
    browser.terminal.type_input(&Input::Key {
        key: gdk::Key::Return,
        state: gdk::ModifierType::empty(),
        base: None,
    });
    browser.popover.popdown();
}

/// Single-quotes `path` for a POSIX shell (also safe in fish): close the
/// quote, escape a literal `'`, reopen it.
fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

/// Whether `key`+`mods` is one of "browse-directory"'s current shortcuts
/// (it may have been rebound), ignoring lock keys like Caps Lock.
fn is_browse_directory_key(state: &App, key: gdk::Key, mods: gdk::ModifierType) -> bool {
    let mods = mods & gtk::accelerator_get_default_mod_mask();
    let keybindings = state.shared.keybindings.borrow();
    keybindings::accels(keybindings.get("browse-directory"))
        .filter_map(parse_accel)
        .any(|(k, m)| k == key && m == mods)
}

fn open(state: &App, tab: &Rc<Tab>) {
    let start = tab_cwd(tab);
    let entry = gtk::SearchEntry::builder()
        .placeholder_text("Type to filter this folder…")
        .build();
    let path_label = gtk::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(pango::EllipsizeMode::Start)
        .css_classes(["dim-label", "caption"])
        .build();
    let go = toolbar_button(
        "go-next-symbolic",
        &shortcut_hint(&state.shared, "cd into this folder", "browse-directory"),
    );
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    header.append(&path_label);
    header.append(&go);
    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(360)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_width_request(420);
    content.append(&header);
    content.append(&entry);
    content.append(&scrolled);
    let popover = gtk::Popover::builder()
        .child(&content)
        .has_arrow(false)
        .position(gtk::PositionType::Bottom)
        .build();

    let browser = Rc::new(Browser {
        popover: popover.clone(),
        entry: entry.clone(),
        list: list.clone(),
        view: scrolled.clone(),
        path_label,
        dir: RefCell::new(start.clone()),
        entries: RefCell::default(),
        shown: RefCell::default(),
        terminal: tab.terminal.clone(),
    });
    enter_dir(&browser, start);

    entry.connect_search_changed({
        let browser = browser.clone();
        move |e| refilter(&browser, &e.text())
    });
    entry.connect_activate({
        let browser = browser.clone();
        move |_| activate_selected(&browser)
    });
    list.connect_row_activated({
        let browser = browser.clone();
        move |_, row| activate_index(&browser, row.index())
    });
    go.connect_clicked({
        let weak = Rc::downgrade(state);
        move |_| {
            if let Some(state) = weak.upgrade() {
                confirm(&state);
            }
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed({
        let browser = browser.clone();
        let weak = Rc::downgrade(state);
        move |_, key, _, mods| {
            // The popover is its own GTK root once it has focus, so the
            // window's global shortcut controller never sees a second press
            // of the key that opened it; check for it here instead.
            if let Some(state) = weak.upgrade()
                && is_browse_directory_key(&state, key, mods)
            {
                confirm(&state);
                return glib::Propagation::Stop;
            }
            match key {
                gdk::Key::Down | gdk::Key::KP_Down => move_selection(&browser, 1),
                gdk::Key::Up | gdk::Key::KP_Up => move_selection(&browser, -1),
                gdk::Key::Right | gdk::Key::KP_Right => activate_selected(&browser),
                gdk::Key::Left | gdk::Key::KP_Left => go_up(&browser),
                gdk::Key::BackSpace if browser.entry.text().is_empty() => go_up(&browser),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    });
    entry.add_controller(keys);
    // The entry's own Escape handling (clear filter, then stop-search)
    // swallows the key before the popover's default close-on-Escape sees
    // it; close explicitly once the entry gives up on it.
    entry.connect_stop_search({
        let popover = popover.downgrade();
        move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
        }
    });
    popover.connect_closed({
        let weak = Rc::downgrade(state);
        let terminal = tab.terminal.clone();
        move |_| {
            if let Some(state) = weak.upgrade() {
                state.dir_browser.borrow_mut().take();
            }
            // Closing (confirmed, cancelled, or dismissed) leaves no widget
            // focused otherwise: back to the terminal it was opened from,
            // once the popover's own close has fully let go of the focus
            // chain (compare `show_popover`'s own deferred unparenting).
            let terminal = terminal.clone();
            glib::idle_add_local_once(move || {
                terminal.widget().grab_focus();
            });
        }
    });

    let parent = &state.stack;
    let width = parent.width();
    show_popover(parent, &popover, gdk::Rectangle::new(width / 2, 0, 1, 1));
    entry.grab_focus();
    state.dir_browser.replace(Some(browser));
}

/// Shows `dir`'s subfolders, keeping the filter but resetting the selection.
fn enter_dir(browser: &Rc<Browser>, dir: PathBuf) {
    browser.path_label.set_label(&tilde(&dir));
    browser
        .path_label
        .set_tooltip_text(Some(&dir.display().to_string()));
    browser.entries.replace(list_dir(&dir));
    browser.dir.replace(dir);
    browser.entry.set_text("");
    refilter(browser, "");
}

fn go_up(browser: &Rc<Browser>) {
    let dir = browser.dir.borrow().clone();
    if let Some(parent) = dir.parent() {
        enter_dir(browser, parent.to_path_buf());
    }
}

fn activate_selected(browser: &Rc<Browser>) {
    if let Some(row) = browser.list.selected_row() {
        activate_index(browser, row.index());
    }
}

fn activate_index(browser: &Rc<Browser>, index: i32) {
    let Ok(at) = usize::try_from(index) else {
        return;
    };
    let Some(&i) = browser.shown.borrow().get(at) else {
        return;
    };
    // Cloned and dropped before `enter_dir` reaches `entries` again: the
    // scrutinee's borrow would otherwise outlive the match arm.
    let row = browser.entries.borrow()[i].clone();
    match row {
        Row::Up => go_up(browser),
        Row::Dir { path, .. } => enter_dir(browser, path),
    }
}

/// Up and Down move the highlight through the list while typing stays in
/// the entry (mirrors the quick switcher).
fn move_selection(browser: &Rc<Browser>, delta: i32) {
    let at = browser.list.selected_row().map_or(-1, |row| row.index());
    if let Some(row) = browser.list.row_at_index((at + delta).max(0)) {
        browser.list.select_row(Some(&row));
        if let Some(bounds) = row.compute_bounds(&browser.list) {
            let (top, height) = (bounds.y() as f64, bounds.height() as f64);
            browser.view.vadjustment().clamp_page(top, top + height);
        }
    }
}

/// Re-ranks `entries` against `query` and redraws the list; `..` is pinned
/// first for an empty query and left out while filtering, since typing to
/// go up doesn't make sense.
fn refilter(browser: &Rc<Browser>, query: &str) {
    let entries = browser.entries.borrow();
    let mut order: Vec<usize> = Vec::new();
    if query.trim().is_empty() {
        order.extend(
            entries
                .iter()
                .enumerate()
                .filter(|(_, row)| matches!(row, Row::Up))
                .map(|(i, _)| i),
        );
    }
    let mut scored: Vec<(u32, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, row)| match row {
            Row::Dir { name, .. } => Some((switcher::score(query, name)?, i)),
            Row::Up => None,
        })
        .collect();
    scored.sort_by_key(|&(score, i)| (std::cmp::Reverse(score), i));
    order.extend(scored.into_iter().map(|(_, i)| i));

    browser.list.remove_all();
    for &i in &order {
        browser.list.append(&row_widget(&entries[i]));
    }
    browser
        .list
        .select_row(browser.list.row_at_index(0).as_ref());
    browser.shown.replace(order);
}

fn row_widget(row: &Row) -> gtk::ListBoxRow {
    let (icon, text) = match row {
        Row::Up => ("go-up-symbolic", "..".to_string()),
        Row::Dir { name, .. } => ("folder-symbolic", name.clone()),
    };
    let label = gtk::Label::builder()
        .label(&text)
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::Middle)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.set_margin_top(2);
    content.set_margin_bottom(2);
    content.append(&gtk::Image::from_icon_name(icon));
    content.append(&label);
    gtk::ListBoxRow::builder().child(&content).build()
}

/// `..` (unless `dir` is the filesystem root) then every subfolder,
/// ordinary ones before dotfiles, each alphabetically.
fn list_dir(dir: &Path) -> Vec<Row> {
    let mut rows = Vec::new();
    if dir.parent().is_some() {
        rows.push(Row::Up);
    }
    let mut dirs: Vec<Row> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| Row::Dir {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path(),
        })
        .collect();
    dirs.sort_by_key(|row| match row {
        Row::Dir { name, .. } => (name.starts_with('.'), name.to_lowercase()),
        Row::Up => unreachable!("only Dir rows are sorted"),
    });
    rows.extend(dirs);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_subfolders_before_dotfiles_and_pins_up_except_at_root() {
        let temp = std::env::temp_dir().join(format!("soi-dir-browser-test-{}", Uuid::new_v4()));
        for name in [".hidden", "b", "A", "not-a-dir.txt"] {
            let path = temp.join(name);
            if name.ends_with(".txt") {
                fs::create_dir_all(&temp).unwrap();
                fs::write(&path, "").unwrap();
            } else {
                fs::create_dir_all(&path).unwrap();
            }
        }
        let names: Vec<String> = list_dir(&temp)
            .into_iter()
            .map(|row| match row {
                Row::Up => "..".into(),
                Row::Dir { name, .. } => name,
            })
            .collect();
        assert_eq!(names, ["..", "A", "b", ".hidden"]);
        assert!(
            !list_dir(Path::new("/"))
                .iter()
                .any(|r| matches!(r, Row::Up))
        );
        fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn quotes_paths_for_a_posix_shell() {
        assert_eq!(shell_quote(Path::new("/tmp/plain")), "'/tmp/plain'");
        assert_eq!(
            shell_quote(Path::new("/tmp/it's a folder")),
            "'/tmp/it'\\''s a folder'"
        );
    }
}
