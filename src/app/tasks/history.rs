//! Agent sessions: recording them, the history window, resuming and
//! bookmarking.

use super::*;

pub(in crate::app) fn task_for_tab(shared: &Shared, tab: &Tab) -> Option<TaskContext> {
    let owner = window_of(shared, tab.terminal.widget())?;
    let (_, ws) = workspace_of(&owner, tab.terminal.widget())?;
    ws.task.borrow().clone()
}

pub(in crate::app) fn record_report(
    shared: &Rc<Shared>,
    tab: &Rc<Tab>,
    metadata: crate::agents::SessionMetadata,
) {
    if crate::tasks::validate_id(&metadata.id).is_err() || metadata.provider.len() > 80 {
        return;
    }
    let workspace = window_of(shared, tab.terminal.widget())
        .and_then(|owner| workspace_of(&owner, tab.terminal.widget()));
    let task = workspace
        .as_ref()
        .and_then(|(_, ws)| ws.task.borrow().clone());
    // Named after the task, else the workspace: "claude" alone says little.
    let title = task
        .as_ref()
        .map(|t| t.title.clone())
        .or_else(|| workspace.as_ref().map(|(_, ws)| ws.name.borrow().clone()))
        .filter(|title| !title.trim().is_empty())
        .unwrap_or(metadata.provider.clone());
    let session = AgentSession {
        provider: metadata.provider,
        session_id: metadata.id,
        title,
        directory: tab_cwd(tab),
        task_id: task.map(|t| t.id),
        workspace_id: workspace.map(|(id, _)| id),
        updated: crate::tasks::now(),
    };
    background(
        move || crate::tasks::remember(session),
        |result| {
            if let Err(e) = result {
                crate::log::write(&format!("cannot save agent session: {e}"));
            }
        },
    );
}

pub(in crate::app) fn history(state: &App) {
    let window = gtk::Window::builder()
        .transient_for(&state.window)
        .title("Agent session history")
        .default_width(760)
        .default_height(520)
        .build();
    window.add_css_class("soi-tools");
    close_on_escape(&window);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search task, provider, session ID or directory…")
        .build();
    let weak = window.downgrade();
    search.connect_stop_search(move |_| {
        if let Some(window) = weak.upgrade() {
            close_if_allowed(&window);
        }
    });
    content.append(&search);
    let add = gtk::Button::with_label("Bookmark session…");
    content.append(&add);
    let message = note(&content, "Loading local bookmarks…");
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_show_separators(true);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .vexpand(true)
        .build();
    content.append(&scrolled);
    window.set_child(Some(&content));
    let weak = Rc::downgrade(state);
    let history_window = window.downgrade();
    add.connect_clicked(move |_| {
        if let Some(state) = weak.upgrade() {
            if let Some(window) = history_window.upgrade() {
                window.close();
            }
            bookmark(&state);
        }
    });
    let records = Rc::new(RefCell::new(Vec::<AgentSession>::new()));
    let fill: Rc<dyn Fn(&str)> = {
        let (records, list, message, weak) = (
            records.clone(),
            list.clone(),
            message.clone(),
            Rc::downgrade(state),
        );
        Rc::new(move |query| {
            list.remove_all();
            let sessions = records.borrow();
            let mut count = 0;
            for session in sessions.iter().filter(|s| s.matches(query)) {
                count += 1;
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                row.set_margin_top(8);
                row.set_margin_bottom(8);
                row.set_margin_start(8);
                row.set_margin_end(8);
                let label = gtk::Label::builder()
                    .label(format!(
                        "{} · {}\n{}\n{} · updated {}",
                        session.title,
                        session.provider,
                        session.directory.display(),
                        session.session_id,
                        session.updated
                    ))
                    .xalign(0.0)
                    .hexpand(true)
                    .selectable(true)
                    .wrap(true)
                    .build();
                row.append(&label);
                let resume = gtk::Button::with_label("Resume");
                resume.set_valign(gtk::Align::Center);
                let available = session.resume_command().is_ok() && session.directory.is_dir();
                resume.set_sensitive(available);
                if !available {
                    resume.set_tooltip_text(Some(
                        "Unsupported provider, invalid ID, or missing directory",
                    ));
                }
                let (weak, session, message) = (weak.clone(), session.clone(), message.clone());
                resume.connect_clicked(move |_| {
                    if let Some(state) = weak.upgrade() {
                        match resume_session(&state, &session) {
                            Ok(()) => message.set_label("Opened in a new terminal tab."),
                            Err(e) => message.set_label(&e),
                        }
                    }
                });
                row.append(&resume);
                list.append(&row);
            }
            message.set_label(&format!(
                "{count} matching sessions. Provider-owned conversations stay with the provider."
            ));
        })
    };
    let changed = fill.clone();
    search.connect_search_changed(move |entry| changed(entry.text().as_str()));
    let weak_window = window.downgrade();
    background(
        || History::load(&crate::tasks::history_path()),
        move |result| {
            if weak_window.upgrade().is_none() {
                return;
            }
            match result {
                Ok(history) => {
                    records.replace(history.sessions);
                    fill(search.text().as_str());
                }
                Err(e) => message.set_label(&format!(
                    "Cannot read history: {e}. The file has not been overwritten."
                )),
            }
        },
    );
    window.present();
}

pub(in crate::app) fn resume_session(state: &App, session: &AgentSession) -> Result<(), String> {
    if !session.directory.is_dir() {
        return Err("The session directory is missing. Restore its worktree first.".into());
    }
    let command = as_installed(state, session.resume_command()?);
    // Never change the cwd of an existing running process. Reuse the workspace
    // it ran in while it exists, in whichever window, else one at the same
    // directory; otherwise open a new one at the recorded directory.
    let windows = state.shared.windows();
    let find = |matches: &dyn Fn(&Uuid, &WorkspaceUi) -> bool| {
        windows.iter().find_map(|window| {
            let id = window
                .workspaces
                .borrow()
                .iter()
                .find(|(id, ws)| matches(id, ws))
                .map(|(id, _)| *id)?;
            Some((window.clone(), id))
        })
    };
    let matching = session
        .workspace_id
        .and_then(|wanted| find(&|id, _| *id == wanted))
        .or_else(|| find(&|_, ws| ws.root_dir == session.directory));
    let state = match &matching {
        Some((window, _)) => window,
        None => state,
    };
    if let Some((_, id)) = matching {
        select_workspace(state, id);
    } else {
        let mut ws = Workspace::new(session.directory.clone());
        ws.name = session.title.clone();
        if let Some(task_id) = session.task_id {
            let saved = state.shared.session.borrow();
            for window in &saved.windows {
                for entry in &window.sidebar {
                    let workspaces: &[Workspace] = match entry {
                        Entry::Workspace(workspace) => std::slice::from_ref(workspace),
                        Entry::Group(group) => &group.workspaces,
                    };
                    if let Some(task) = workspaces
                        .iter()
                        .filter_map(|ws| ws.task.as_ref())
                        .find(|task| task.id == task_id)
                    {
                        ws.task = Some(task.clone());
                    }
                }
            }
        }
        insert_workspace(state, ws, None);
    }
    let pane = current_pane(state).ok_or("No terminal pane available")?;
    launch(
        state,
        &pane,
        &session.directory,
        Command {
            argv: command,
            env: Vec::new(),
            agent: None,
        },
    )?;
    state.window.present();
    Ok(())
}

/// Resumes the agent session a restored tab ran, in the tab's shell, so it
/// is a shell again once the agent quits. The command is typed ahead; the
/// shell reads it when it has started.
pub(in crate::app) fn resume_agent(state: &App, tab: &Rc<Tab>, session: &SessionMetadata) {
    if tab.resume.borrow().as_ref() == Some(session) {
        return;
    }
    // Kept until the agent quits, also when it can't start now.
    tab.resume.replace(Some(session.clone()));
    // What it shows is new: save it.
    tab.untouched.set(false);
    tab.terminal.defer_start_for_resume();
    let shell = state.shared.settings.borrow().shell_command();
    RESUMES.with_borrow_mut(|queue| {
        queue.push(ResumeRequest {
            shared: Rc::downgrade(&state.shared),
            tab: Rc::downgrade(tab),
            session: session.clone(),
            shell: shell.first().cloned().unwrap_or_else(|| "/bin/sh".into()),
        });
    });
    RESUMING.with(|running| {
        if !running.replace(true) {
            glib::spawn_future_local(drain_resumes());
        }
    });
}

struct ResumeRequest {
    shared: std::rc::Weak<Shared>,
    tab: std::rc::Weak<Tab>,
    session: SessionMetadata,
    shell: String,
}

thread_local! {
    // One probe at a time, not one waiting OS thread per restored agent.
    static RESUMES: RefCell<Vec<ResumeRequest>> = const { RefCell::new(Vec::new()) };
    static RESUMING: Cell<bool> = const { Cell::new(false) };
}

async fn drain_resumes() {
    loop {
        // Let window construction finish, and service input between resumes.
        glib::timeout_future(Duration::from_millis(1)).await;
        let request = RESUMES.with_borrow_mut(|queue| {
            let index = queue
                .iter()
                .position(|request| {
                    request
                        .tab
                        .upgrade()
                        .is_some_and(|tab| tab.terminal.widget().is_mapped())
                })
                .unwrap_or(0);
            (!queue.is_empty()).then(|| queue.remove(index))
        });
        let Some(request) = request else {
            RESUMING.with(|running| running.set(false));
            return;
        };
        if !resume_is_live(&request) {
            discard_resume(&request);
            continue;
        }
        let session = request.session.clone();
        let shell = request.shell.clone();
        let result = gio::spawn_blocking(move || prepare_resume(&session, &shell)).await;
        // Cancelling quit must not strand a completed resume.
        while request
            .shared
            .upgrade()
            .is_some_and(|shared| shared.shutting_down.get())
            && request
                .tab
                .upgrade()
                .is_some_and(|tab| tab.terminal.widget().root().is_some())
        {
            glib::timeout_future(Duration::from_millis(20)).await;
        }
        if !resume_is_live(&request) {
            discard_resume(&request);
            continue;
        }
        let Some(tab) = request.tab.upgrade() else {
            continue;
        };
        match result {
            Ok(Ok(resume)) => {
                let command = if tab.terminal.set_start_env(AGENT_PATH_VAR, &resume.path) {
                    resume.via_env()
                } else {
                    resume.inline()
                };
                tab.terminal.type_ahead(&command);
            }
            Ok(Err(error)) => crate::log::write(&format!(
                "cannot resume {}: {error}",
                request.session.provider
            )),
            Err(_) => crate::log::write("agent resume preparation stopped unexpectedly"),
        }
        tab.terminal.finish_resume();
    }
}

fn discard_resume(request: &ResumeRequest) {
    let Some(tab) = request.tab.upgrade() else {
        return;
    };
    let superseded = RESUMES.with_borrow(|queue| {
        queue
            .iter()
            .any(|next| std::rc::Weak::ptr_eq(&next.tab, &request.tab))
    });
    // A report can clear or replace the saved session while its probe runs.
    // Do not strand that terminal, or release a newer request's startup hold.
    if !superseded && tab.terminal.widget().root().is_some() {
        tab.terminal.finish_resume();
    }
}

fn resume_is_live(request: &ResumeRequest) -> bool {
    let (Some(shared), Some(tab)) = (request.shared.upgrade(), request.tab.upgrade()) else {
        return false;
    };
    tab.resume.borrow().as_ref() == Some(&request.session)
        && window_of(&shared, tab.terminal.widget()).is_some_and(|state| !state.closing.get())
}

/// Where a resumed agent's PATH reaches the shell: its environment, set
/// when the shell starts.
const AGENT_PATH_VAR: &str = "SOI_AGENT_PATH";

/// An agent's resume command, ready to type into its tab's shell.
#[derive(Debug)]
struct PreparedResume {
    /// The PATH the agent was found on, for it to run with.
    path: String,
    /// The agent and its arguments, each quoted for the shell.
    words: String,
}

impl PreparedResume {
    /// For a shell started with `AGENT_PATH_VAR` set to `path`. Short, as
    /// it must be: it's typed before the shell reads it, and until then the
    /// terminal keeps at most 1024 bytes of a line (MAX_CANON on macOS),
    /// less than a PATH can be.
    fn via_env(&self) -> String {
        format!("/usr/bin/env PATH=\"${AGENT_PATH_VAR}\" {}\r", self.words)
    }

    /// With the PATH written out: for a shell that started already.
    fn inline(&self) -> String {
        // `prepare_resume_on_path` checked that `path` quotes.
        let path = quote_resume_word(&self.path).unwrap_or_default();
        format!("/usr/bin/env PATH={path} {}\r", self.words)
    }
}

fn prepare_resume(session: &SessionMetadata, shell: &str) -> Result<PreparedResume, String> {
    let path = crate::agents::agent_path(shell);
    prepare_resume_on_path(session, &path)
}

fn prepare_resume_on_path(session: &SessionMetadata, path: &str) -> Result<PreparedResume, String> {
    let mut command = session.resume_command()?;
    let executable = crate::agents::find_program(&command[0], path)
        .ok_or_else(|| format!("cannot find {} on Soi's startup PATH", command[0]))?;
    let executable = executable
        .to_str()
        .filter(|_| executable.is_absolute())
        .ok_or("The agent executable must have an absolute UTF-8 path.")?;
    if crate::presets::Compat::of(&command[0], path).standalone {
        command.insert(1, "--standalone".into());
    }
    // The interactive shell may reset PATH while starting. Use the executable
    // we actually found, and give it the same PATH used to discover its tools.
    command[0] = executable.to_string();
    let words = command
        .iter()
        .map(|word| quote_resume_word(word))
        .collect::<Result<Vec<_>, _>>()?;
    quote_resume_word(path)?;
    Ok(PreparedResume {
        path: path.to_string(),
        words: words.join(" "),
    })
}

fn quote_resume_word(word: &str) -> Result<String, String> {
    if word.chars().any(char::is_control) {
        return Err("Agent resume paths and arguments must not contain control characters.".into());
    }
    Ok(format!("'{}'", word.replace('\'', "'\\''")))
}

/// `command` with what the tool needs as installed (see `Compat`).
fn as_installed(state: &App, mut command: Vec<String>) -> Vec<String> {
    if crate::presets::Compat::of(&command[0], &agent_path(state)).standalone {
        command.insert(1, "--standalone".into());
    }
    command
}

pub(in crate::app) fn bookmark(state: &App) {
    let Some(ws) = active_workspace(state) else {
        return;
    };
    let workspace_id = state.active.get();
    let (dialog, content, save, _) = dialog(state, "Bookmark agent session", "Save");
    let title = field(
        &content,
        "Title",
        &ws.task
            .borrow()
            .as_ref()
            .map(|t| t.title.clone())
            .unwrap_or_else(|| ws.name.borrow().clone()),
    );
    let provider = field(
        &content,
        "Provider (claude, opencode, pi, codex, or another name)",
        "opencode",
    );
    let id = field(&content, "Provider session ID", "");
    let error = note(
        &content,
        "Claude hook reports create bookmarks automatically. Other sessions can be linked here.",
    );
    let weak = Rc::downgrade(state);
    let weak_dialog = dialog.downgrade();
    save.connect_clicked(move |save| {
        let Some(dialog) = weak_dialog.upgrade() else {
            return;
        };
        if let Err(e) = crate::tasks::validate_id(id.text().as_str()) {
            error.set_label(&e);
            return;
        }
        if title.text().trim().is_empty() || provider.text().trim().is_empty() {
            error.set_label("Enter a title and provider.");
            return;
        }
        let session = AgentSession {
            provider: provider.text().trim().into(),
            session_id: id.text().into(),
            title: title.text().trim().into(),
            directory: ws.root_dir.clone(),
            task_id: ws.task.borrow().as_ref().map(|t| t.id),
            workspace_id,
            updated: crate::tasks::now(),
        };
        save.set_sensitive(false);
        let (dialog, error, weak, save) =
            (dialog.clone(), error.clone(), weak.clone(), save.clone());
        background(
            move || crate::tasks::remember(session),
            move |result| {
                save.set_sensitive(true);
                match result {
                    Ok(()) => {
                        dialog.close();
                        if let Some(state) = weak.upgrade() {
                            history(&state);
                        }
                    }
                    Err(e) => error.set_label(&e),
                }
            },
        );
    });
    dialog.present();
}

#[cfg(test)]
mod resume_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    struct Tools(PathBuf);

    impl Tools {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("soi-resume-{}", Uuid::new_v4()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }

        fn install(&self, name: &str) -> String {
            let dir = self.0.join("tools it's;$");
            fs::create_dir_all(&dir).unwrap();
            let executable = dir.join(name);
            fs::write(
                &executable,
                concat!(
                    "#!/bin/sh\n",
                    "if [ \"$1\" = --version ]; then printf '2.4.2\\n'; exit 0; fi\n",
                    "printf '%s\\000' \"$@\"\n",
                    "printf 'PATH=%s\\000' \"$PATH\"\n",
                ),
            )
            .unwrap();
            fs::set_permissions(executable, fs::Permissions::from_mode(0o700)).unwrap();
            format!("{}:/usr/bin:/bin", dir.display())
        }
    }

    impl Drop for Tools {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resumes_resolved_opencode_when_the_interactive_shell_has_a_different_path() {
        let tools = Tools::new();
        let path = tools.install("opencode");
        let session = SessionMetadata {
            provider: "opencode".into(),
            id: "abc-123".into(),
        };
        let resume = prepare_resume_on_path(&session, &path).unwrap();
        let expected = format!("--standalone\0--session\0abc-123\0PATH={path}\0");
        for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"] {
            if !Path::new(shell).exists() {
                continue;
            }
            for command in [resume.via_env(), resume.inline()] {
                let output = Command::new(shell)
                    .args(["-f", "-c", command.trim_end_matches('\r')])
                    .env_clear()
                    .env("HOME", &tools.0)
                    .env("ZDOTDIR", &tools.0)
                    .env("PATH", "/usr/bin:/bin")
                    .env(AGENT_PATH_VAR, &path)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{shell}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                assert_eq!(output.stdout, expected.as_bytes(), "{shell}: {command}");
            }
        }
        assert_eq!(
            session.id, "abc-123",
            "preparation must not alter saved metadata"
        );
    }

    #[test]
    fn latest_sessions_keep_their_continue_argument() {
        let tools = Tools::new();
        let path = tools.install("claude");
        let session = SessionMetadata {
            provider: "claude".into(),
            id: String::new(),
        };
        let command = prepare_resume_on_path(&session, &path).unwrap().via_env();
        let output = Command::new("/bin/sh")
            .args(["-c", command.trim_end_matches('\r')])
            .env("PATH", "/usr/bin:/bin")
            .env(AGENT_PATH_VAR, &path)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            output.stdout,
            format!("--continue\0PATH={path}\0").as_bytes()
        );
    }

    #[test]
    fn typed_resume_fits_a_terminal_line_whatever_the_path() {
        let tools = Tools::new();
        let found = tools.install("claude");
        // Longer than the 1024 bytes a terminal keeps of a line typed ahead.
        let long: Vec<String> = (0..200).map(|i| format!("/opt/tools-{i}/bin")).collect();
        let path = format!("{found}:{}", long.join(":"));
        let session = SessionMetadata {
            provider: "claude".into(),
            id: String::new(),
        };
        let resume = prepare_resume_on_path(&session, &path).unwrap();
        assert!(resume.inline().len() > 1024);
        assert!(resume.via_env().len() < 1024, "{}", resume.via_env());
        assert!(!resume.via_env().contains("/opt/tools-"));
    }

    #[test]
    fn missing_executable_is_a_lookup_error_not_an_installation_claim() {
        let tools = Tools::new();
        let session = SessionMetadata {
            provider: "opencode".into(),
            id: "abc-123".into(),
        };
        let error = prepare_resume_on_path(&session, tools.0.to_str().unwrap()).unwrap_err();
        assert!(error.contains("startup PATH"));
        assert!(!error.contains("not installed"));
        assert_eq!(session.id, "abc-123");
    }

    #[test]
    fn resume_quoting_rejects_control_characters_and_escapes_apostrophes() {
        assert_eq!(
            quote_resume_word("/tools/it's here").unwrap(),
            "'/tools/it'\\''s here'"
        );
        for word in ["bad\rcommand", "bad\ncommand", "bad\0path", "bad\x1bpath"] {
            assert!(quote_resume_word(word).is_err());
        }
    }
}
