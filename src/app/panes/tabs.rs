//! The tabs in a pane and its tab strip.

use super::*;

/// Opens a tab in `cwd` (default: the current tab's directory) and shows it.
pub(in crate::app) fn new_tab(state: &App, pane: &gtk::Box, cwd: Option<PathBuf>) {
    let cwd = cwd.or_else(|| state.panes.borrow().get(pane).map(|pane| pane_cwd(pane)));
    new_main_tab(state, cwd);
}

/// Adds a tab with a shell in `cwd` at the end; returns its index. A tab
/// that had `id` before shows its saved output.
pub(in crate::app) fn add_tab(
    state: &App,
    pane: &gtk::Box,
    cwd: &Path,
    id: Option<Uuid>,
) -> Option<usize> {
    add_command_tab(state, pane, cwd, id, None, &[])
}

/// Like `add_tab`, running `command` instead of the shell when given, with
/// `extra_env` added to its environment.
pub(in crate::app) fn add_command_tab(
    state: &App,
    pane: &gtk::Box,
    cwd: &Path,
    id: Option<Uuid>,
    command: Option<Vec<String>>,
    extra_env: &[(String, String)],
) -> Option<usize> {
    state.shared.session_dirty.set(true);
    let info = state.panes.borrow().get(pane).cloned()?;
    if !info.tabs.borrow().is_empty() {
        return None; // One terminal per pane; new terminals belong in main tabs or splits.
    }
    let cwd = if cwd.is_dir() {
        cwd.to_path_buf()
    } else if command.is_some() {
        // Explicit agent/resume launches must never silently fall back to home.
        return None;
    } else {
        home_dir()
    };
    let shell = command.is_none();
    let (command, scrollback, scroll_speed, blink, integration, image_paste_bridge) = {
        let settings = state.shared.settings.borrow();
        (
            command.unwrap_or_else(|| settings.shell_command()),
            settings.scrollback_lines(),
            settings.scroll_speed(),
            settings.cursor_blink(),
            settings.shell_integration(),
            settings.image_paste_bridge(),
        )
    };
    let restoring = id.is_some();
    let id = id.unwrap_or_else(Uuid::new_v4);
    // Lets shell configs detect soi, and agents report to it.
    let mut env = panel::tab_env(id);
    env.push(("TERM_PROGRAM".into(), "soi".into()));
    if !shell {
        // Agents and the tools they run see the PATH of the user's shell.
        env.push(("PATH".into(), tasks::agent_path(state)));
    }
    env.extend(extra_env.iter().cloned());
    let command = if shell && integration {
        crate::shell_integration::wrap(command, &mut env)
    } else {
        command
    };
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let program = (!shell).then(|| command.first().cloned()).flatten();
    let terminal = TermView::new(
        command,
        &cwd,
        &env,
        &state.shared.theme.borrow(),
        scrollback as usize,
    );
    terminal.set_cursor_blink(blink);
    terminal.set_scroll_speed(scroll_speed);
    terminal.set_image_paste_bridge(image_paste_bridge);
    if let Some(program) = &program {
        terminal.set_program(program);
    }
    if restoring {
        terminal.defer_start_for_restore();
    }

    let title = gtk::Label::builder()
        .label(tilde(&cwd))
        .xalign(0.0)
        .width_chars(TITLE_MIN_CHARS)
        .max_width_chars(28)
        .ellipsize(pango::EllipsizeMode::End)
        .build();
    let close = header_button(
        &["window-close-symbolic"],
        &shortcut_hint(&state.shared, "Close tab", "close-tab"),
    );
    let dot = panel::new_dot();
    let progress = gtk::ProgressBar::builder()
        .css_classes(["tab-progress"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    let button = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    button.add_css_class("pane-tab");
    button.append(&dot);
    button.append(&title);
    button.append(&progress);
    button.append(&close);
    info.strip.append(&button);
    info.stack.add_child(terminal.container());

    let tab = Rc::new(Tab {
        id,
        terminal: terminal.clone(),
        agent: RefCell::default(),
        agent_inactive: Cell::new(false),
        resume: RefCell::default(),
        dot,
        button: button.clone(),
        title,
        reported_progress: Cell::new(None),
        close: close.clone(),
        cwd,
        saved_output: Cell::new(0),
        output_save: RefCell::default(),
        untouched: Cell::new(restoring),
    });
    if restoring {
        restore_output(&state.shared, &tab);
    }
    info.tabs.borrow_mut().push(tab.clone());
    let index = info.tabs.borrow().len() - 1;
    panel::register(&state.shared, &tab);

    // Runs `f` for this tab, in whichever window and pane it is now (tabs
    // can be dragged to other panes).
    let for_tab = |f: fn(&App, &gtk::Box, &Rc<Tab>)| {
        let shared = Rc::downgrade(&state.shared);
        let tab_ref = Rc::downgrade(&tab);
        move || {
            if let (Some(shared), Some(tab)) = (shared.upgrade(), tab_ref.upgrade())
                && let Some(state) = window_of(&shared, tab.terminal.widget())
                && let Some(pane) = pane_of(&state, tab.terminal.widget())
            {
                f(&state, &pane, &tab);
            }
        }
    };
    let close_this = for_tab(request_close_tab);
    close.connect_clicked(move |_| close_this());
    let exited = for_tab(close_tab);
    terminal.connect_exited(exited);
    let focused = for_tab(|state, pane, _| set_focused(state, pane));
    let focus = gtk::EventControllerFocus::new();
    focus.connect_enter(move |_| focused());
    terminal.widget().add_controller(focus);
    let (shared, tab_ref) = (Rc::downgrade(&state.shared), Rc::downgrade(&tab));
    terminal.connect_input(move |input| {
        if let (Some(shared), Some(tab)) = (shared.upgrade(), tab_ref.upgrade()) {
            tab.untouched.set(false);
            if let Some(state) = window_of(&shared, tab.terminal.widget()) {
                mirror_input(&state, &tab, input);
            }
        }
    });
    let (shared, tab_ref) = (Rc::downgrade(&state.shared), Rc::downgrade(&tab));
    terminal.connect_progress(move |reported| {
        show_progress(&progress, reported);
        if let (Some(shared), Some(tab)) = (shared.upgrade(), tab_ref.upgrade()) {
            tab.reported_progress.set(reported);
            if let Some(state) = window_of(&shared, tab.terminal.widget())
                && let Some((id, _)) = workspace_of(&state, tab.terminal.widget())
            {
                update_workspace_progress(&state, id);
            }
        }
    });
    // Shells set several titles in a row while starting up (or restoring);
    // showing only the last keeps the tab from flickering.
    let tab_ref = Rc::downgrade(&tab);
    let shared = Rc::downgrade(&state.shared);
    let pending: Rc<RefCell<Option<String>>> = Rc::default();
    terminal.connect_title_changed(move |title| {
        if title.is_empty() {
            return;
        }
        let scheduled = pending.replace(Some(title.to_string())).is_some();
        if scheduled {
            return;
        }
        let (tab_ref, pending, shared) = (tab_ref.clone(), pending.clone(), shared.clone());
        glib::timeout_add_local_once(TITLE_SETTLE, move || {
            if let Some(title) = pending.take()
                && let Some(tab) = tab_ref.upgrade()
                && tab.title.text() != title
            {
                tab.title.set_text(&title);
                if let Some(shared) = shared.upgrade()
                    && let Some(state) = window_of(&shared, tab.terminal.widget())
                    && let Some((_, ws)) = workspace_of(&state, tab.terminal.widget())
                    && let Some(main) = main_tab_of(&ws, tab.terminal.widget())
                    && main.last_focus.upgrade().as_ref()
                        == pane_of(&state, tab.terminal.widget()).as_ref()
                {
                    main.name.replace(title);
                    refresh_main_tabs(&ws);
                }
            }
        });
    });

    update_tab_strip(&info);
    Some(index)
}

fn restore_output(shared: &Rc<Shared>, tab: &Rc<Tab>) {
    let id = tab.id;
    restore_output_with(
        shared,
        tab,
        async move {
            gio::spawn_blocking(move || session::scrollback::load(id))
                .await
                .map_err(|_| "The saved-output reader stopped unexpectedly.".to_string())?
                .map_err(|error| error.to_string())
        },
        std::time::Duration::from_secs(5),
    );
}

/// Only an accepted, timely result can enable saving over the original. The
/// worker may finish after timeout, but its late result is never applied.
pub(in crate::app) fn restore_output_with(
    shared: &Rc<Shared>,
    tab: &Rc<Tab>,
    read: impl std::future::Future<Output = Result<Option<String>, String>> + 'static,
    timeout: std::time::Duration,
) {
    session::scrollback::preserve(tab.id);
    tab.terminal.defer_start_for_restore();
    let (shared, weak) = (Rc::downgrade(shared), Rc::downgrade(tab));
    glib::spawn_future_local(async move {
        let result = match glib::future_with_timeout(timeout, read).await {
            Ok(result) => result,
            Err(_) => Err("Restoring saved output exceeded its deadline. The disk read may still finish in the background.".into()),
        };
        // A cancelled quit must not strand a restoration that completed while
        // shutdown's modal dialog was open.
        loop {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            if !shared.shutting_down.get() {
                break;
            }
            drop(shared);
            if weak.upgrade().is_none() {
                return;
            }
            glib::timeout_future(std::time::Duration::from_millis(20)).await;
        }
        let (Some(shared), Some(tab)) = (shared.upgrade(), weak.upgrade()) else {
            return;
        };
        let Some(window) = tab.terminal.widget().root().and_downcast::<gtk::Window>() else {
            return;
        };
        match result {
            Ok(saved) => {
                tab.terminal.widget().set_tooltip_text(None);
                if let Some(saved) = saved {
                    let shared_ref = Rc::downgrade(&shared);
                    drop(shared);
                    drop(tab);
                    drop(window);
                    if !replay_saved_output(&shared_ref, &weak, &saved).await {
                        return;
                    }
                    let Some(tab) = weak.upgrade() else { return };
                    tab.terminal.restore("\x1b[2m── restored ──\x1b[0m\r\n");
                    session::scrollback::allow_save(tab.id);
                    tab.terminal.finish_restore();
                } else {
                    tab.untouched.set(false);
                    session::scrollback::allow_save(tab.id);
                    tab.terminal.finish_restore();
                }
            }
            Err(error) => {
                tab.terminal.widget().set_tooltip_text(Some(&error));
                let dialog = gtk::AlertDialog::builder()
                    .message("Saved terminal output could not be restored")
                    .detail(format!("{error}\n\nRetry, or start a fresh terminal while keeping the original saved output. If you start fresh, new output in this tab will not be saved during this run."))
                    .buttons(["Retry", "Start fresh (keep saved output)"])
                    .cancel_button(0).default_button(0).modal(true).build();
                let (shared, weak) = (Rc::downgrade(&shared), Rc::downgrade(&tab));
                dialog.choose(Some(&window), gio::Cancellable::NONE, move |choice| {
                    let (Some(shared), Some(tab)) = (shared.upgrade(), weak.upgrade()) else {
                        return;
                    };
                    if shared.shutting_down.get() || tab.terminal.widget().root().is_none() {
                        return;
                    }
                    match choice {
                        Ok(0) => restore_output(&shared, &tab),
                        Ok(1) => tab.terminal.finish_restore(),
                        _ => {}
                    }
                });
            }
        }
    });
}

async fn replay_saved_output(
    shared: &std::rc::Weak<Shared>,
    tab: &std::rc::Weak<Tab>,
    saved: &str,
) -> bool {
    let mut offset = 0;
    loop {
        // Do not retain a tab or window across yields: closing it must release
        // its terminal even when there is megabytes of output left to replay.
        let paused = {
            let (Some(shared), Some(tab)) = (shared.upgrade(), tab.upgrade()) else {
                return false;
            };
            if tab.terminal.widget().root().is_none() {
                return false;
            }
            if shared.shutting_down.get() {
                true
            } else {
                if offset == saved.len() {
                    return true;
                }
                offset += tab.terminal.restore_chunk(&saved[offset..]);
                false
            }
        };
        glib::timeout_future(std::time::Duration::from_millis(if paused {
            20
        } else {
            1
        }))
        .await;
    }
}

/// How long a tab waits for a shell's titles to settle before showing one.
const TITLE_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);
/// The narrowest a tab's title gets, so tabs don't resize with short titles.
const TITLE_MIN_CHARS: i32 = 16;

pub(in crate::app) fn tab_index(state: &App, pane: &gtk::Box, tab: &Rc<Tab>) -> Option<usize> {
    let panes = state.panes.borrow();
    let tabs = panes.get(pane)?.tabs.borrow();
    tabs.iter().position(|t| Rc::ptr_eq(t, tab))
}

/// Shows tab `index` of a pane (clamped), focusing it if asked.
pub(in crate::app) fn activate_tab(state: &App, pane: &gtk::Box, index: usize, focus: bool) {
    state.shared.session_dirty.set(true);
    let Some(info) = state.panes.borrow().get(pane).cloned() else {
        return;
    };
    let tab = {
        let tabs = info.tabs.borrow();
        let index = index.min(tabs.len().saturating_sub(1));
        for (i, tab) in tabs.iter().enumerate() {
            if i == index {
                tab.button.add_css_class("active");
            } else {
                tab.button.remove_css_class("active");
            }
        }
        info.active.set(index);
        tabs.get(index).cloned()
    };
    if let Some(tab) = tab {
        info.stack.set_visible_child(tab.terminal.container());
        if focus {
            if let Some((workspace, ws)) = workspace_of(state, pane)
                && let Some(main) = main_tab_of(&ws, pane)
            {
                select_main_tab_id(state, workspace, main.id);
            }
            tab.terminal.widget().grab_focus();
        }
    }
    panel::schedule_seen(&state.shared);
}

/// With a single tab, the header shows just its title, like a plain pane.
pub(in crate::app) fn update_tab_strip(info: &Pane) {
    let tabs = info.tabs.borrow();
    let single = tabs.len() == 1;
    if single {
        info.strip.add_css_class("single");
    } else {
        info.strip.remove_css_class("single");
    }
    for tab in tabs.iter() {
        tab.close.set_visible(!single);
    }
    if let Some(header) = info.strip.parent() {
        update_header(&header);
    }
}

/// A pane alone in its main tab, with one terminal, shows no header: the
/// main tab shows its title, agent and progress, and the tab bar its buttons.
pub(in crate::app) fn update_header(header: &gtk::Widget) {
    let Some(pane) = header.parent() else {
        return;
    };
    let split = pane.parent().is_none_or(|p| p.is::<gtk::Paned>());
    let tabs = header
        .first_child()
        .map_or(0, |strip| strip.observe_children().n_items());
    header.set_visible(split || tabs > 1);
}

/// Closes a tab; closing the last one closes the pane.
pub(in crate::app) fn close_tab(state: &App, pane: &gtk::Box, tab: &Rc<Tab>) {
    state.shared.session_dirty.set(true);
    if state.closing.get() {
        return;
    }
    let Some(info) = state.panes.borrow().get(pane).cloned() else {
        return;
    };
    let Some(index) = tab_index(state, pane, tab) else {
        return;
    };
    if info.tabs.borrow().len() == 1 {
        close_pane(state, pane);
        return;
    }
    let removed = info.tabs.borrow_mut().remove(index);
    remember_closed(state, &removed);
    info.strip.remove(&removed.button);
    info.stack.remove(removed.terminal.container());
    let active = info.active.get();
    let next = if index < active { active - 1 } else { active };
    update_tab_strip(&info);
    activate_tab(state, pane, next, true);
}

/// Closes a tab, asking first if a program is still running in it.
pub(in crate::app) fn request_close_tab(state: &App, pane: &gtk::Box, tab: &Rc<Tab>) {
    let running: Vec<String> = tab.terminal.running_program().into_iter().collect();
    let (weak, pane_ref, tab_ref) = (Rc::downgrade(state), pane.downgrade(), Rc::downgrade(tab));
    confirm_close(state, "this tab", running, move || {
        if let (Some(state), Some(pane), Some(tab)) =
            (weak.upgrade(), pane_ref.upgrade(), tab_ref.upgrade())
        {
            close_tab(&state, &pane, &tab);
        }
    });
}

/// Keeps what's needed to reopen a tab being closed: its folder, and its
/// output, saved like that of open tabs so it survives a restart.
pub(in crate::app) fn remember_closed(state: &App, tab: &Tab) {
    if let Err(err) = session::scrollback::save(tab.id, &tab.terminal.export(SAVED_LINES)) {
        crate::log::write(&format!("failed to save output: {err}"));
    }
    remember(
        &state.shared,
        Closed::Tab {
            id: tab.id,
            cwd: tab_cwd(tab),
        },
    );
}

/// Adds something closed to what can be reopened.
pub(in crate::app) fn remember(shared: &Shared, closed: Closed) {
    let mut session = shared.session.borrow_mut();
    session.closed.push(closed);
    if session.closed.len() > CLOSED {
        session.closed.remove(0);
    }
    shared.session_dirty.set(true);
}

/// Opens what was closed last again: a tab in the focused pane (a fresh
/// shell in its folder, below its output), or a workspace as it was.
pub(in crate::app) fn reopen_tab(state: &App) {
    let Some(closed) = state.shared.session.borrow_mut().closed.pop() else {
        return;
    };
    state.shared.session_dirty.set(true);
    match closed {
        Closed::Tab { id, cwd } => {
            if let Some(workspace) = state.active.get() {
                let saved = crate::session::WorkspaceTab {
                    id: Uuid::new_v4(),
                    name: "Terminal".into(),
                    focused_pane: 0,
                    layout: Layout::Pane {
                        cwd,
                        tabs: Vec::new(),
                        active: 0,
                        ids: vec![id],
                        agents: Vec::new(),
                        inactive_agents: Vec::new(),
                        zoomed: false,
                    },
                };
                add_main_tab(state, workspace, &saved);
                select_main_tab_id(state, workspace, saved.id);
            }
        }
        Closed::MainTab(tab) => {
            if let Some(workspace) = state.active.get() {
                add_main_tab(state, workspace, &tab);
                select_main_tab_id(state, workspace, tab.id);
            }
        }
        Closed::Workspace(ws) => reopen_workspace(state, ws),
    }
}

/// Shows progress on the main tabs and in the workspace's sidebar row too:
/// of all their terminals together, so it's seen from other tabs and
/// workspaces.
pub(in crate::app) fn update_workspace_progress(state: &App, id: Uuid) {
    if let Some(ws) = state.workspaces.borrow().get(&id) {
        for tab in ws.tabs.borrow().iter() {
            show_progress(&tab.progress, combined(&reported(state, &tab_panes(tab))));
        }
    }
    let Some(row) = find_row(state, &id.to_string()) else {
        return;
    };
    let Some(bar) = panel::find_descendant(row.upcast_ref(), &|w| w.has_css_class("ws-progress"))
        .and_downcast::<gtk::ProgressBar>()
    else {
        return;
    };
    show_progress(
        &bar,
        combined(&reported(state, &workspace_panes(state, id))),
    );
}

/// What the terminals in `panes` report of their progress.
fn reported(state: &App, panes_in: &[gtk::Box]) -> Vec<Progress> {
    let panes = state.panes.borrow();
    panes_in
        .iter()
        .filter_map(|pane| panes.get(pane))
        .flat_map(|pane| {
            let tabs = pane.tabs.borrow();
            tabs.iter()
                .filter_map(|tab| tab.reported_progress.get())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Several programs' progress as one: errors first, else how far they
/// are on average, else busy.
fn combined(reported: &[Progress]) -> Option<Progress> {
    let percents: Vec<u32> = reported
        .iter()
        .filter_map(|p| match p {
            Progress::Normal(n) | Progress::Error(n) | Progress::Paused(n) => Some(*n as u32),
            Progress::Indeterminate => None,
        })
        .collect();
    let average = match percents.len() {
        0 => 0,
        n => (percents.iter().sum::<u32>() / n as u32) as u8,
    };
    if reported.iter().any(|p| matches!(p, Progress::Error(_))) {
        Some(Progress::Error(average))
    } else if !percents.is_empty() {
        let paused = reported.iter().all(|p| matches!(p, Progress::Paused(_)));
        Some(if paused {
            Progress::Paused(average)
        } else {
            Progress::Normal(average)
        })
    } else {
        reported.first().copied()
    }
}

/// How often a busy bar (no percentage) moves.
const PULSE: std::time::Duration = std::time::Duration::from_millis(80);

/// Shows a program's progress on its tab: a bar, red for errors, dimmed
/// while paused, moving back and forth when it can't tell how far it is.
fn show_progress(bar: &gtk::ProgressBar, progress: Option<Progress>) {
    for class in ["error", "paused", "indeterminate"] {
        bar.remove_css_class(class);
    }
    let (fraction, class) = match progress {
        None => {
            bar.set_visible(false);
            return;
        }
        Some(Progress::Normal(percent)) => (percent, None),
        Some(Progress::Error(percent)) => (percent, Some("error")),
        Some(Progress::Paused(percent)) => (percent, Some("paused")),
        Some(Progress::Indeterminate) => (0, Some("indeterminate")),
    };
    if let Some(class) = class {
        bar.add_css_class(class);
    }
    if class == Some("indeterminate") && !bar.has_css_class("pulsing") {
        bar.add_css_class("pulsing");
        bar.set_pulse_step(0.05);
        let weak = bar.downgrade();
        glib::timeout_add_local(PULSE, move || match weak.upgrade() {
            Some(bar) if bar.has_css_class("indeterminate") => {
                bar.pulse();
                glib::ControlFlow::Continue
            }
            Some(bar) => {
                bar.remove_css_class("pulsing");
                glib::ControlFlow::Break
            }
            None => glib::ControlFlow::Break,
        });
    }
    bar.set_fraction(f64::from(fraction) / 100.0);
    bar.set_tooltip_text(Some(&match progress {
        Some(Progress::Indeterminate) => "Busy".to_string(),
        Some(Progress::Error(_)) => format!("{fraction}%, with errors"),
        Some(Progress::Paused(_)) => format!("{fraction}%, paused"),
        _ => format!("{fraction}%"),
    }));
    bar.set_visible(true);
}
