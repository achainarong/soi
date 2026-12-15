//! The GTK user interface: a sidebar of (optionally grouped) workspaces and,
//! per workspace, main tabs with independent trees of terminal split panes.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene, pango};
use uuid::Uuid;

use crate::agents::{Agent, SessionMetadata};
use crate::dirs::home_dir;
use crate::keybindings::{self, BINDINGS, Keybindings};
use crate::platform::Snap;
use crate::session::{self, Closed, Entry, Group, Layout, Session, WindowSession, Workspace};
use crate::settings::{self, Settings};
use crate::term::{Input, Progress, TermView};
use crate::theme::{self, TerminalTheme};

mod actions;
mod changes;
mod dir_browser;
mod layout_drag;
mod panel;
mod panes;
mod persist;
mod preview;
mod requests;
mod settings_window;
mod sidebar;
mod switcher;
mod task_view;
mod tasks;
mod window;
mod workspace_tabs;
mod workspaces;

#[cfg(feature = "gui-tests")]
#[expect(clippy::unwrap_used, reason = "a failed check should panic")]
mod css_tests;
#[cfg(feature = "gui-tests")]
pub(crate) mod gui_tests;
#[cfg(feature = "gui-tests")]
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed check should panic"
)]
mod window_tests;

use actions::*;
use panes::*;
use persist::*;
use settings_window::*;
use sidebar::*;
use window::*;
use workspace_tabs::*;
use workspaces::*;

const APP_ID: &str = "dev.soi.Soi";
const DEV_APP_ID: &str = "dev.soi.Soi.Dev";
/// How soon a change soi makes (a tab, a split, a workspace) is saved. New
/// windows and closing windows are saved immediately; quitting saves all.
const SAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// How often the session is checked for changes nothing reports: a shell's
/// `cd`, window sizes, divider drags. A crash loses at most this much.
const SAVE_CHECK_EVERY: u32 = 60;
/// How often terminal output is saved, in case soi doesn't quit normally.
const OUTPUT_SAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(120);
/// How long after start the terminals not shown start (see
/// `start_unshown_terminals`): the shown ones get their size first.
const UNSHOWN_START_DELAY: std::time::Duration = std::time::Duration::from_millis(500);
/// How much of each terminal's output comes back after a restart.
const SAVED_LINES: usize = 2000;
const MIN_OPACITY: f64 = 0.2;
/// How many closed tabs and workspaces can be reopened.
const CLOSED: usize = 20;

/// Layout only; colors come from the terminal theme (see `apply_colors`).
const CSS: &str = "
.pane { border: 1px solid transparent; }
/* One scale: text normal or 0.8em; spacing 2, 4, 8, 12px (24 above an empty list); corners 6px;
   small buttons a 16px icon with 4px around it. */
.caption { font-size: 0.8em; }
.group-name, .soi-windows-title, .agents-title { font-weight: bold; font-size: 0.8em; }
.pane-header { padding: 2px 4px; }
.pane-header button, .group-toggle, .group-add, .ws-close, .soi-windows-action {
  min-width: 16px; min-height: 16px; padding: 4px; border-radius: 6px;
}
.group-toggle, .group-add, .ws-close { border: none; background: none; box-shadow: none; }
.pane-tab { padding: 0 0 0 8px; margin: 2px 0; border-radius: 6px; }
.ws-name { font-weight: bold; }
.ws-worktree { font-weight: bold; }
.ws-close { opacity: 0; }
row:hover .ws-close, row:selected .ws-close, .ws-close:focus-visible { opacity: 1; }
.soi-sidebar, .soi-sidebar list { background-color: transparent; }
.soi-toolbar { padding: 4px 8px; }
.soi-windows-title { padding: 4px 8px 0; }
.agent-dot { font-size: 0.8em; }
.tab-progress { min-width: 36px; }
.tab-progress trough, .tab-progress progress { min-height: 3px; }
.agents-title { padding-left: 4px; }
.agents-count { font-weight: bold; font-size: 0.8em; }
.agents-notice { padding: 4px; }
.agents-notices list row { margin: 2px 6px; border-radius: 6px; }
.agents-search { margin: 0 8px 4px; min-height: 0; font-size: 0.85em; }
.agents-filters { margin: 0 8px 4px; }
.agents-filters dropdown > button { padding: 2px 8px; min-height: 0; font-size: 0.8em; font-weight: normal; }
.agents-clear { font-size: 0.8em; padding: 2px 8px; min-height: 0; }
.soi-term-scrollbar { opacity: 0; transition: opacity 200ms ease; }
.soi-term-scrollbar.visible, .soi-term-scrollbar:hover { opacity: 1; }
";

// Linux signal numbers, used to save the session before quitting.
const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

/// A terminal session in a pane, with stable identity for agent reports and output.
struct Tab {
    /// Tells agents' reports apart (`SOI_TAB_ID`).
    id: Uuid,
    terminal: TermView,
    /// The coding agent running here, if any.
    agent: RefCell<Agent>,
    /// Manual panel organization, independent of the process/activity state.
    agent_inactive: Cell<bool>,
    /// The session of the agent running here, as it reported it, to resume
    /// it after a restart.
    resume: RefCell<Option<SessionMetadata>>,
    /// Marks the tab when its agent needs you.
    dot: gtk::Label,
    /// Terminal title and status in the pane header.
    button: gtk::Box,
    title: gtk::Label,
    /// What the program reports of its progress (OSC 9;4), when it does
    /// (shown in `button`).
    reported_progress: Cell<Option<Progress>>,
    close: gtk::Button,
    /// Directory the shell was started in.
    cwd: PathBuf,
    /// `TermView::output_serial` when the output was last saved.
    saved_output: Cell<u64>,
    output_save: RefCell<Option<(u64, crate::dirs::SaveReceipt)>>,
    /// Restored, and nothing happened since but the shell starting: its saved
    /// output stays as it is (else each restart adds a greeting to it).
    untouched: Cell<bool>,
}

/// Live state of one terminal pane. The pane widget is a `gtk::Box`
/// (header + terminal) and is the key in `State::panes`.
struct Pane {
    tabs: RefCell<Vec<Rc<Tab>>>,
    active: Cell<usize>,
    /// Shows the active tab's terminal.
    stack: gtk::Stack,
    /// The tabs in the header.
    strip: gtk::Box,
    drop_hint: gtk::Box,
}

impl Pane {
    fn current(&self) -> Option<Rc<Tab>> {
        self.tabs.borrow().get(self.active.get()).cloned()
    }

    fn terminal(&self) -> Option<TermView> {
        self.current().map(|tab| tab.terminal.clone())
    }
}

/// What all windows share: settings, theme and profile.
struct Shared {
    /// Open windows, oldest first (closed ones drop out).
    windows: RefCell<Vec<Weak<State>>>,
    /// All contexts, including closed windows that can be reopened.
    session: RefCell<Session>,
    /// Retry failed saves, and persist legacy sessions with new identities.
    session_dirty: Cell<bool>,
    session_save: RefCell<Option<(Session, crate::dirs::SaveReceipt)>>,
    persisted_session: RefCell<Option<Session>>,
    recovery_error: Option<String>,
    save_warning_shown: Cell<bool>,
    save_failure: RefCell<Option<String>>,
    shutting_down: Cell<bool>,
    task_views: RefCell<Vec<Weak<task_view::View>>>,
    settings: RefCell<Settings>,
    /// Detected theme with the user's settings applied on top.
    theme: RefCell<TerminalTheme>,
    /// Interface colors (from the terminal theme, at the chosen opacity).
    background_css: gtk::CssProvider,
    settings_window: glib::WeakRef<gtk::Window>,
    /// Name of the active settings profile.
    profile: RefCell<String>,
    keybindings: RefCell<Keybindings>,
    /// The settings window's pages, to stay on the same page when rebuilt.
    settings_stack: glib::WeakRef<gtk::Stack>,
    /// Shown once on the shortcuts page (e.g. that a key moved).
    shortcut_note: RefCell<Option<String>>,
    /// Text size factor (zoom in/out), for all terminals.
    zoom: Cell<f64>,
    /// Every tab by id, for agents' reports and the agents panel.
    tabs: RefCell<HashMap<Uuid, Weak<Tab>>>,
    /// What the agents panels show now (see `panel::refresh`).
    agents_shown: RefCell<String>,
    report_listener: RefCell<Option<panel::ReportListener>>,
    layout_drag: RefCell<layout_drag::LayoutDrag>,
}

impl Shared {
    /// The open windows, oldest first, without those being closed.
    fn windows(&self) -> Vec<App> {
        self.windows
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|window| !window.closing.get())
            .collect()
    }
}

struct WorkspaceUi {
    name: RefCell<String>,
    root_dir: PathBuf,
    task: RefCell<Option<crate::tasks::TaskContext>>,
    /// Stack page, holding `plan_split`.
    holder: gtk::Box,
    /// The terminals, and on the right the plan while it is shown, with a
    /// divider between them to drag.
    plan_split: gtk::Paned,
    tab_strip: gtk::Box,
    tab_stack: gtk::Stack,
    tabs: RefCell<Vec<Rc<MainTabUi>>>,
    active_tab: Cell<usize>,
    /// How wide the plan was last, for the next time it opens.
    plan_width: Cell<i32>,
    /// The plan beside the terminal, while it is shown (see `preview::toggle_for`).
    plan_panel: RefCell<Option<Rc<preview::Plan>>>,
}

struct MainTabUi {
    id: Uuid,
    name: RefCell<String>,
    button: gtk::Box,
    label: gtk::Label,
    /// Its agents' state and its programs' progress, for when a pane alone
    /// in the tab hides its header (see `update_header`).
    dot: gtk::Label,
    progress: gtk::ProgressBar,
    layout: gtk::Box,
    last_focus: glib::WeakRef<gtk::Box>,
    zoomed: glib::WeakRef<gtk::Box>,
    broadcast: Cell<bool>,
}

impl WorkspaceUi {
    /// A workspace always has a tab: closing its last one adds a fresh one
    /// (see `remove_main_tab_ui`). The index is clamped anyway, so a stale
    /// `active_tab` shows the last tab rather than aborting the app.
    fn current_tab(&self) -> Rc<MainTabUi> {
        let tabs = self.tabs.borrow();
        let last = tabs.len().saturating_sub(1);
        tabs[self.active_tab.get().min(last)].clone()
    }
}

/// Sidebar structure; workspace details live in `State::workspaces`.
enum Node {
    Workspace(Uuid),
    Group {
        id: Uuid,
        name: String,
        collapsed: bool,
        /// See `crate::session::Group::collection`.
        collection: Option<String>,
        workspaces: Vec<Uuid>,
    },
}

struct State {
    /// The context shown, which can change (see `swap_context`).
    id: Cell<Uuid>,
    window: gtk::ApplicationWindow,
    sidebar: gtk::ScrolledWindow,
    list: gtk::ListBox,
    stack: gtk::Stack,
    tree: RefCell<Vec<Node>>,
    workspaces: RefCell<HashMap<Uuid, Rc<WorkspaceUi>>>,
    panes: RefCell<HashMap<gtk::Box, Rc<Pane>>>,
    /// Divider ratio for each split, kept until the split has a size to apply it to.
    ratios: RefCell<HashMap<gtk::Paned, Rc<Cell<Option<f64>>>>>,
    active: Cell<Option<Uuid>>,
    focused: glib::WeakRef<gtk::Box>,
    rebuilding: Cell<bool>,
    closing: Cell<bool>,
    /// The user agreed to close the window although programs still run.
    close_confirmed: Cell<bool>,
    /// When the window was last typed in (see `WindowSession::last_used`).
    last_used: Cell<u64>,
    shared: Rc<Shared>,
    /// The window's name, shown in its title and sidebar.
    name: RefCell<String>,
    /// Shows the name; opens the window switcher.
    window_button: gtk::MenuButton,
    window_label: gtk::Label,
    /// The window switcher's contents (see `fill_switcher`).
    window_list: gtk::Box,
    /// The Tasks menu (see `fill_task_menu`).
    task_menu: gio::Menu,
    /// The window's keyboard shortcuts, rebuilt when they're changed.
    shortcuts: RefCell<Option<gtk::ShortcutController>>,
    drop_hint: RefCell<Option<(gtk::ListBoxRow, &'static str)>>,
    /// The workspace last shown in each group (`None`: ungrouped ones), to
    /// come back to it when switching groups.
    last_in_group: RefCell<HashMap<Option<Uuid>, Uuid>>,
    /// Holds the profile switcher in the sidebar toolbar.
    profile_slot: gtk::Box,
    /// The agents panel, its toggle and notifications.
    agents: panel::AgentsUi,
    /// The folder browser, while it is open (see `dir_browser::toggle`).
    dir_browser: RefCell<Option<Rc<dir_browser::Browser>>>,
}

type App = Rc<State>;

#[derive(Clone, Copy)]
enum Dir {
    Left,
    Right,
    Up,
    Down,
}

pub fn run() -> glib::ExitCode {
    glib::set_application_name("Soi");
    // In dev mode a separate app, so it runs next to the installed soi
    // instead of opening a window in it.
    let id = if crate::dev_mode() {
        DEV_APP_ID
    } else {
        APP_ID
    };
    let app = gtk::Application::builder().application_id(id).build();
    let shared: Rc<OnceCell<Rc<Shared>>> = Rc::default();
    let shutdown = shared.clone();
    app.connect_activate(move |app| match shared.get() {
        // Started again while running (e.g. from the app menu).
        Some(shared) if !shared.shutting_down.get() => reopen_last(shared),
        Some(_) => {}
        None => {
            let shared = shared.get_or_init(|| init_shared(app));
            panel::listen(shared);
            session::make_private();
            restore_windows(shared);
        }
    });
    let result = app.run();
    // app.quit() bypasses window close requests. Save handlers have already
    // run; release live PTYs and finish their reaping before Rust exits.
    if let Some(shared) = shutdown.get() {
        for window in shared.windows() {
            release_terminals(&window);
        }
    }
    crate::term::wait_for_shutdown();
    // Saves still queued on the writer thread would die with the process.
    if !shutdown
        .get()
        .is_some_and(|shared| shared.shutting_down.get())
        && let Err(error) = crate::dirs::flush_timeout(std::time::Duration::from_secs(5))
    {
        crate::log::write(&error);
    }
    result
}

/// Brings back the saved context used last or, with none saved, the window
/// used last. A new, empty window only when there's no context at all.
fn reopen_last(shared: &Rc<Shared>) {
    let saved = shared
        .session
        .borrow()
        .last_closed()
        .map(|context| context.id);
    if let Some(id) = saved {
        open_window_context(shared, id);
    } else if let Some(window) = shared
        .windows()
        .into_iter()
        .max_by_key(|window| window.last_used.get())
    {
        window.window.present();
    } else {
        new_window(shared, None, true);
    }
}

fn restore_windows(shared: &Rc<Shared>) {
    let windows = shared.session.borrow().windows_to_open();
    if windows.is_empty() {
        new_window(shared, None, true);
    }
    for window in &windows {
        new_window(shared, Some(window), true);
    }
    // Once the shown terminals have their size, the others start too, so
    // agents in every tab come back without visiting it.
    let weak = Rc::downgrade(shared);
    glib::timeout_add_local_once(UNSHOWN_START_DELAY, move || {
        if let Some(shared) = weak.upgrade() {
            start_unshown_terminals(&shared);
        }
    });
}

/// Sets up what all windows share: styles, settings, saving.
fn init_shared(app: &gtk::Application) -> Rc<Shared> {
    // Matches the installed icon (`make install`), for windows and the
    // taskbar. Only possible once GTK is running, i.e. in here.
    gtk::Window::set_default_icon_name(APP_ID);
    #[expect(clippy::expect_used, reason = "GTK started, so it has a display")]
    let display = gdk::Display::default().expect("no display");
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let background_css = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &display,
        &background_css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let profile = settings::active_profile();
    let settings = Settings::load_profile(&profile);
    let theme = effective_theme(&settings);
    let (session, recovery_error) = match Session::try_restored() {
        Ok(session) => (session, None),
        Err(error) => {
            crate::log::write(&error);
            (Session::default(), Some(error))
        }
    };
    let zoom = session
        .zoom
        .map_or(1.0, |zoom| zoom.clamp(MIN_ZOOM, MAX_ZOOM));
    let shared = Rc::new(Shared {
        persisted_session: RefCell::new(recovery_error.is_none().then(|| session.clone())),
        session_save: RefCell::default(),
        recovery_error,
        save_warning_shown: Cell::new(false),
        save_failure: RefCell::default(),
        shutting_down: Cell::new(false),
        task_views: RefCell::default(),
        windows: RefCell::default(),
        session: RefCell::new(session),
        session_dirty: Cell::new(true),
        settings: RefCell::new(settings),
        theme: RefCell::new(theme),
        background_css,
        settings_window: glib::WeakRef::new(),
        profile: RefCell::new(profile),
        keybindings: RefCell::new(Keybindings::load()),
        settings_stack: glib::WeakRef::new(),
        shortcut_note: RefCell::default(),
        zoom: Cell::new(zoom),
        tabs: RefCell::default(),
        agents_shown: RefCell::default(),
        report_listener: RefCell::default(),
        layout_drag: RefCell::default(),
    });
    // The terminals' font with the zoom and window scale, before any opens.
    apply_settings(&shared);
    panel::start(&shared);
    panel::install_app_action(app, &shared);

    let weak = Rc::downgrade(&shared);
    let ticks = Cell::new(0u32);
    glib::timeout_add_local(SAVE_INTERVAL, move || match weak.upgrade() {
        Some(shared) => {
            if shared.shutting_down.get() {
                return glib::ControlFlow::Continue;
            }
            crate::dirs::retry_pending(false);
            persistence_warning(&shared);
            let check = ticks.get().is_multiple_of(SAVE_CHECK_EVERY);
            ticks.set(ticks.get().wrapping_add(1));
            if check || shared.session_dirty.get() {
                let started = std::time::Instant::now();
                save_all(&shared);
                prune_output(&shared);
                crate::log::if_slow("session save", started);
            }
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
    let weak = Rc::downgrade(&shared);
    glib::timeout_add_local(OUTPUT_SAVE_INTERVAL, move || match weak.upgrade() {
        Some(shared) => {
            if !shared.shutting_down.get() {
                save_output_gradually(&shared);
            }
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
    for signal in [SIGHUP, SIGINT, SIGTERM] {
        let weak = Rc::downgrade(&shared);
        let app = app.clone();
        glib_unix::unix_signal_add_local(signal, move || {
            match weak.upgrade() {
                Some(shared) => save_and_quit(&shared),
                None => app.quit(),
            }
            glib::ControlFlow::Break
        });
    }
    // Also what macOS runs for Cmd+Q, the app menu and the Dock's Quit.
    let quit_action = gio::SimpleAction::new("quit", None);
    let weak = Rc::downgrade(&shared);
    quit_action.connect_activate(move |_, _| {
        if let Some(shared) = weak.upgrade() {
            quit(&shared);
        }
    });
    app.add_action(&quit_action);
    shared
}

/// Quits soi (the quit shortcut, or the Dock's Quit on a Mac). Unlike
/// closing the windows one by one, all of them come back next time. Asks
/// first when programs would be stopped.
fn quit(shared: &Rc<Shared>) {
    if shared.shutting_down.get() {
        return;
    }
    let windows = shared.windows();
    let Some(front) = windows
        .iter()
        .find(|state| state.window.is_active())
        .or(windows.first())
    else {
        save_and_quit(shared);
        return;
    };
    let mut running: Vec<String> = windows
        .iter()
        .flat_map(|state| running_in(state, &all_panes(state)))
        .collect();
    running.sort();
    running.dedup();
    let weak = Rc::downgrade(shared);
    confirm_close(front, "soi", running, move || {
        if let Some(shared) = weak.upgrade() {
            save_and_quit(&shared);
        }
    });
}

/// Saves every window's layout and output without blocking the GTK main loop.
fn save_and_quit(shared: &Rc<Shared>) {
    if shared.shutting_down.replace(true) {
        return;
    }
    for state in shared.windows() {
        finish_inline_renames(&state, true);
    }
    let dialog = gtk::Window::builder()
        .title("Saving Soi")
        .css_classes(["soi-tools", "soi-saving"])
        .modal(true)
        .resizable(false)
        .default_width(380)
        .build();
    if let Some(app) = gio::Application::default().and_downcast::<gtk::Application>() {
        dialog.set_application(Some(&app));
    }
    if let Some(front) = shared.windows().first() {
        dialog.set_transient_for(Some(&front.window));
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);
    let spinner = gtk::Spinner::new();
    let label = gtk::Label::builder()
        .label("Saving layouts and terminal output…")
        .wrap(true)
        .max_width_chars(55)
        .build();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_halign(gtk::Align::End);
    let retry = gtk::Button::with_label("Retry");
    let discard = gtk::Button::with_label("Quit without saving");
    let cancel = gtk::Button::with_label("Cancel quitting");
    retry.set_visible(false);
    discard.set_visible(false);
    cancel.set_visible(false);
    buttons.append(&cancel);
    buttons.append(&discard);
    buttons.append(&retry);
    content.append(&spinner);
    content.append(&label);
    content.append(&buttons);
    dialog.set_child(Some(&content));
    dialog.connect_close_request(|_| glib::Propagation::Stop);
    set_shutdown_sensitive(shared, false);
    let weak = Rc::downgrade(shared);
    let (window, label_retry, spinner_retry, discard_retry, cancel_retry) = (
        dialog.downgrade(),
        label.clone(),
        spinner.clone(),
        discard.clone(),
        cancel.clone(),
    );
    retry.connect_clicked(move |retry| {
        if let (Some(shared), Some(window)) = (weak.upgrade(), window.upgrade()) {
            shutdown_attempt(
                &shared,
                &window,
                &label_retry,
                &spinner_retry,
                retry,
                &discard_retry,
                &cancel_retry,
            );
        }
    });
    let weak = Rc::downgrade(shared);
    let window = dialog.downgrade();
    discard.connect_clicked(move |_| {
        if let (Some(shared), Some(window)) = (weak.upgrade(), window.upgrade()) {
            finish_shutdown(&shared, &window);
        }
    });
    let weak = Rc::downgrade(shared);
    let window = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let (Some(shared), Some(window)) = (weak.upgrade(), window.upgrade()) {
            shared.shutting_down.set(false);
            for state in shared.windows() {
                state.close_confirmed.set(false);
            }
            set_shutdown_sensitive(&shared, true);
            window.destroy();
        }
    });
    dialog.present();
    shutdown_attempt(shared, &dialog, &label, &spinner, &retry, &discard, &cancel);
}

fn set_shutdown_sensitive(shared: &Shared, sensitive: bool) {
    for state in shared.windows() {
        if let Some(child) = state.window.child() {
            child.set_sensitive(sensitive);
        }
    }
    for view in shared.task_views.borrow().iter().filter_map(Weak::upgrade) {
        if let Some(child) = view.window.child() {
            child.set_sensitive(sensitive);
        }
    }
}

async fn save_open_plans(shared: &Shared) -> Result<(), String> {
    let plans = shared
        .windows()
        .iter()
        .flat_map(|state| {
            state
                .workspaces
                .borrow()
                .values()
                .filter_map(|ws| ws.plan_panel.borrow().clone())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let views = shared
        .task_views
        .borrow()
        .iter()
        .filter_map(Weak::upgrade)
        .collect::<Vec<_>>();
    for plan in plans {
        plan.save_for_shutdown().await?;
    }
    for view in views {
        task_view::save_for_shutdown(&view).await?;
    }
    Ok(())
}

fn shutdown_attempt(
    shared: &Rc<Shared>,
    dialog: &gtk::Window,
    label: &gtk::Label,
    spinner: &gtk::Spinner,
    retry: &gtk::Button,
    discard: &gtk::Button,
    cancel: &gtk::Button,
) {
    spinner.start();
    spinner.set_visible(true);
    label.set_label("Saving plans, layouts and terminal output…");
    retry.set_visible(false);
    discard.set_visible(false);
    cancel.set_visible(false);
    let weak = Rc::downgrade(shared);
    let (dialog, label, spinner, retry, discard, cancel) = (
        dialog.clone(),
        label.clone(),
        spinner.clone(),
        retry.clone(),
        discard.clone(),
        cancel.clone(),
    );
    glib::spawn_future_local(async move {
        let result = glib::future_with_timeout(std::time::Duration::from_secs(5), async {
            let shared = weak
                .upgrade()
                .ok_or("The application closed while saving.")?;
            save_open_plans(&shared).await?;
            save_all(&shared);
            save_output(&shared, &shared.windows());
            crate::dirs::retry_pending(true);
            gio::spawn_blocking(|| crate::dirs::flush_timeout(std::time::Duration::from_secs(5)))
                .await
                .map_err(|_| "The save worker stopped unexpectedly.".to_string())??;
            acknowledge_session(&shared);
            if let Some(error) = shared
                .recovery_error
                .clone()
                .or_else(|| shared.save_failure.borrow().clone())
            {
                return Err(error);
            }
            if shared.session_dirty.get() {
                return Err("The latest session layout has not been saved.".into());
            }
            Ok(())
        })
        .await;
        let Some(shared) = weak.upgrade() else {
            dialog.destroy();
            return;
        };
        let error = match result {
            Ok(Ok(())) => {
                finish_shutdown(&shared, &dialog);
                return;
            }
            Ok(Err(error)) => error,
            Err(_) => "Saving exceeded the five-second deadline. The disk operation may still finish in the background.".into(),
        };
        spinner.stop();
        spinner.set_visible(false);
        label.set_label(&format!(
            "Saving could not finish. Your unsaved changes may be lost if you quit.\n\n{error}"
        ));
        retry.set_visible(shared.recovery_error.is_none());
        discard.set_visible(true);
        cancel.set_visible(true);
    });
}

fn finish_shutdown(shared: &Shared, dialog: &gtk::Window) {
    dialog.destroy();
    for window in shared.windows() {
        release_terminals(&window);
        window.closing.set(true);
        window.window.close();
    }
    if let Some(app) = gio::Application::default() {
        app.quit();
    }
}

fn persistence_warning(shared: &Shared) {
    let error = shared
        .recovery_error
        .clone()
        .or_else(|| shared.save_failure.borrow().clone())
        .or_else(crate::dirs::save_error);
    let Some(error) = error else {
        shared.save_warning_shown.set(false);
        return;
    };
    if shared.save_warning_shown.replace(true) {
        return;
    }
    let detail = if shared.recovery_error.is_some() {
        format!(
            "{error}\n\nThe original session and saved output are preserved. Automatic layout saving and output cleanup are disabled for this run. Repair or back up the session file, then restart Soi."
        )
    } else {
        format!("{error}\n\nSoi will retry automatically. Changes are not yet safely saved.")
    };
    gtk::AlertDialog::builder()
        .message("Soi could not save or restore your session")
        .detail(detail)
        .build()
        .show(shared.windows().first().map(|state| &state.window));
}

/// `~/foo` for paths under the home directory.
fn tilde(path: &Path) -> String {
    match path.strip_prefix(home_dir()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Current branch (or short commit) of the git repo at `dir`, if any.
fn git_branch(dir: &Path) -> Option<String> {
    let dot_git = dir.join(".git");
    let git_dir = if dot_git.is_file() {
        // Worktree or submodule: `.git` is a file pointing at the real dir.
        let content = fs::read_to_string(&dot_git).ok()?;
        dir.join(content.strip_prefix("gitdir:")?.trim())
    } else {
        dot_git
    };
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        Some(branch) => Some(branch.to_string()),
        None => Some(head.get(..7)?.to_string()),
    }
}
