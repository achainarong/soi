//! A main-thread harness: each check starts GTK in its own isolated process.

#![expect(clippy::unwrap_used, reason = "a failed check should panic")]

use std::process::ExitCode;

pub(crate) fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (exact, filter) = match args.as_slice() {
        [] => (false, ""),
        [flag] if flag == "--list" => {
            for (name, _) in checks() {
                println!("{name}");
            }
            return ExitCode::SUCCESS;
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("Usage: gui [--list | FILTER | --exact NAME]");
            return ExitCode::SUCCESS;
        }
        [filter] if !filter.starts_with('-') => (false, filter.as_str()),
        [flag, filter] if flag == "--exact" => (true, filter.as_str()),
        _ => {
            eprintln!("Usage: gui [--list | FILTER | --exact NAME]");
            return ExitCode::FAILURE;
        }
    };
    let selected: Vec<_> = checks()
        .filter(|(name, _)| {
            if exact {
                *name == filter
            } else {
                name.contains(filter)
            }
        })
        .collect();
    if selected.is_empty() {
        eprintln!("No GUI checks match {filter:?}");
        return ExitCode::FAILURE;
    }
    let mut failed = 0;
    for (name, check) in &selected {
        let result = std::panic::catch_unwind(check);
        println!(
            "{name} ... {}",
            if result.is_ok() { "ok" } else { "FAILED" }
        );
        failed += usize::from(result.is_err());
    }
    println!(
        "GUI checks: {} passed; {failed} failed",
        selected.len() - failed
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn checks() -> impl Iterator<Item = (&'static str, fn())> {
    super::window_tests::CHECKS
        .iter()
        .copied()
        .chain([("gtk_checks", super::css_tests::gtk_checks as fn())])
        .chain([
            (
                "startup_slow_agent_probe_keeps_ui_responsive",
                startup_slow_agent_probe_keeps_ui_responsive as fn(),
            ),
            (
                "startup_closed_tabs_ignore_prepared_resumes",
                startup_closed_tabs_ignore_prepared_resumes as fn(),
            ),
            (
                "startup_scrollback_replay_yields_and_preserves_text",
                startup_scrollback_replay_yields_and_preserves_text as fn(),
            ),
            (
                "startup_process_creation_keeps_input_and_ui_responsive",
                startup_process_creation_keeps_input_and_ui_responsive as fn(),
            ),
            (
                "startup_closing_during_replay_preserves_original_output",
                startup_closing_during_replay_preserves_original_output as fn(),
            ),
            (
                "startup_closing_during_spawn_discards_late_process",
                startup_closing_during_spawn_discards_late_process as fn(),
            ),
            (
                "startup_superseded_resumes_do_not_strand_the_terminal",
                startup_superseded_resumes_do_not_strand_the_terminal as fn(),
            ),
        ])
}

use super::*;

fn startup_application() -> (gtk::Application, Rc<Shared>) {
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .application_id(format!("dev.soi.Test.Run{}", Uuid::new_v4().simple()))
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    app.set_default();
    let shared = init_shared(&app);
    shared.settings.borrow_mut().shell = Some("/bin/sh".into());
    shared.settings.borrow_mut().desktop_notifications = Some(false);
    (app, shared)
}

fn startup_wait(mut check: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let context = glib::MainContext::default();
    while !check() {
        assert!(
            std::time::Instant::now() < deadline,
            "startup check timed out"
        );
        for _ in 0..100 {
            if !context.pending() {
                break;
            }
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn startup_heartbeat() -> (Rc<Cell<usize>>, glib::SourceId) {
    let ticks = Rc::new(Cell::new(0));
    let count = ticks.clone();
    let source = glib::timeout_add_local(std::time::Duration::from_millis(1), move || {
        count.set(count.get() + 1);
        glib::ControlFlow::Continue
    });
    (ticks, source)
}

fn startup_slow_shell(shared: &Shared) {
    use std::os::unix::fs::PermissionsExt;
    let bin = home_dir().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let shell = bin.join("slow-shell");
    fs::write(
        &shell,
        r#"#!/bin/sh
export PATH="$HOME/bin:$PATH"
if [ "$1" = "-l" ]; then
    touch "$HOME/probe-started"
    while [ ! -f "$HOME/probe-release" ]; do sleep 0.01; done
    touch "$HOME/probe-finished"
    printenv PATH
else
    exec /bin/sh
fi
"#,
    )
    .unwrap();
    let agent = bin.join("pi");
    fs::write(
        &agent,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$HOME/resumed\"\n",
    )
    .unwrap();
    let opencode = bin.join("opencode");
    fs::write(
        &opencode,
        r#"#!/bin/sh
if [ "$1" = "--version" ]; then
    touch "$HOME/version-started"
    while [ ! -f "$HOME/version-release" ]; do sleep 0.01; done
    touch "$HOME/version-finished"
    echo 2.0.0
else
    printf '%s\n' "$*" >> "$HOME/resumed"
fi
"#,
    )
    .unwrap();
    for path in [&shell, &agent, &opencode] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    shared.settings.borrow_mut().shell = Some(shell.to_string_lossy().into_owned());
}

fn startup_slow_agent_probe_keeps_ui_responsive() {
    super::window_tests::isolated("startup_slow_agent_probe_keeps_ui_responsive", || {
        let (_app, shared) = startup_application();
        startup_slow_shell(&shared);
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        let session = SessionMetadata {
            provider: "opencode".into(),
            id: "startup-123".into(),
        };
        tasks::resume_agent(&window, &tab, &session);
        tasks::resume_agent(&window, &tab, &session);
        let (ticks, source) = startup_heartbeat();
        startup_wait(|| home_dir().join("probe-started").exists() && ticks.get() >= 8);
        assert!(!home_dir().join("probe-finished").exists());
        assert!(
            tab.terminal.pid().is_none(),
            "shell waits for resume preparation"
        );
        fs::write(home_dir().join("probe-release"), "").unwrap();
        startup_wait(|| home_dir().join("version-started").exists());
        let before_version = ticks.get();
        startup_wait(|| ticks.get() >= before_version + 8);
        assert!(!home_dir().join("version-finished").exists());
        assert!(tab.terminal.pid().is_none());
        fs::write(home_dir().join("version-release"), "").unwrap();
        startup_wait(|| home_dir().join("resumed").exists());
        assert_eq!(
            fs::read_to_string(home_dir().join("resumed")).unwrap(),
            "--standalone --session startup-123\n"
        );
        source.remove();
        window.window.close();
    });
}

fn startup_closed_tabs_ignore_prepared_resumes() {
    super::window_tests::isolated("startup_closed_tabs_ignore_prepared_resumes", || {
        let (_app, shared) = startup_application();
        startup_slow_shell(&shared);
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        tasks::resume_agent(
            &window,
            &tab,
            &SessionMetadata {
                provider: "pi".into(),
                id: "closed".into(),
            },
        );
        startup_wait(|| home_dir().join("probe-started").exists());
        let weak = Rc::downgrade(&tab);
        release_terminals(&window);
        drop(tab);
        assert!(
            weak.upgrade().is_none(),
            "resume queue must not own a closed tab"
        );
        fs::write(home_dir().join("probe-release"), "").unwrap();
        startup_wait(|| home_dir().join("probe-finished").exists());
        // Drain completion, not just the helper's output.
        let (ticks, source) = startup_heartbeat();
        startup_wait(|| ticks.get() >= 20);
        assert!(!home_dir().join("resumed").exists());
        source.remove();
        window.window.close();
    });
}

fn startup_scrollback_replay_yields_and_preserves_text() {
    super::window_tests::isolated(
        "startup_scrollback_replay_yields_and_preserves_text",
        || {
            let (_app, shared) = startup_application();
            let window = new_window(&shared, None, true);
            let pane = current_pane(&window).unwrap();
            let tab = window.panes.borrow()[&pane].current().unwrap();
            tab.terminal.defer_start_for_resume();
            let saved = format!(
                "{}last-restored-line",
                "\x1b[31m界é\x1b[0m\r\n".repeat(10_000)
            );
            let expected = TermView::new(
                vec!["/bin/sh".into()],
                &home_dir(),
                &[],
                &shared.theme.borrow(),
                20_000,
            );
            expected.restore(&saved);
            expected.restore("\x1b[2m── restored ──\x1b[0m\r\n");
            let (ticks, source) = startup_heartbeat();
            panes::restore_output_with(
                &shared,
                &tab,
                async move { Ok(Some(saved)) },
                std::time::Duration::from_secs(5),
            );
            startup_wait(|| ticks.get() >= 2);
            assert!(
                !tab.terminal.export(10).contains("last-restored-line"),
                "replay must yield before finishing"
            );
            assert!(tab.terminal.pid().is_none());
            startup_wait(|| tab.terminal.export(10).contains("── restored ──"));
            assert_eq!(
                tab.terminal.export(100),
                expected.export(100),
                "chunk boundaries preserve Unicode, colors and escape sequences"
            );
            tab.terminal.finish_resume();
            source.remove();
            window.window.close();
        },
    );
}

fn startup_process_creation_keeps_input_and_ui_responsive() {
    super::window_tests::isolated(
        "startup_process_creation_keeps_input_and_ui_responsive",
        || {
            let (_app, shared) = startup_application();
            let window = new_window(&shared, None, true);
            let pane = current_pane(&window).unwrap();
            let tab = window.panes.borrow()[&pane].current().unwrap();
            tab.terminal
                .set_spawn_delay_for_test(std::time::Duration::from_millis(300));
            tab.terminal
                .type_ahead("printf 'once\\n' >> \"$HOME/spawn-input\"\r");
            tab.terminal.start_unshown(800, 600);
            // Input arriving after the spawn request is taken must not be lost.
            tab.terminal.type_input(&Input::Text(
                "printf 'twice\\n' >> \"$HOME/spawn-input\"\r".into(),
            ));
            tab.terminal.start_unshown(900, 700);
            let (ticks, source) = startup_heartbeat();
            startup_wait(|| ticks.get() >= 8);
            assert!(
                tab.terminal.pid().is_none(),
                "UI runs while process creation is pending"
            );
            startup_wait(|| {
                fs::read_to_string(home_dir().join("spawn-input"))
                    .is_ok_and(|text| text == "once\ntwice\n")
            });
            source.remove();
            window.window.close();
        },
    );
}

fn startup_closing_during_replay_preserves_original_output() {
    super::window_tests::isolated(
        "startup_closing_during_replay_preserves_original_output",
        || {
            let (_app, shared) = startup_application();
            let window = new_window(&shared, None, true);
            let pane = current_pane(&window).unwrap();
            let tab = window.panes.borrow()[&pane].current().unwrap();
            let id = tab.id;
            let saved = format!(
                "{}last-restored-line",
                "large saved output\r\n".repeat(50_000)
            );
            panes::restore_output_with(
                &shared,
                &tab,
                async move { Ok(Some(saved)) },
                std::time::Duration::from_secs(5),
            );
            startup_wait(|| tab.terminal.export(10).contains("large saved output"));
            assert!(!tab.terminal.export(10).contains("last-restored-line"));
            let weak = Rc::downgrade(&tab);
            release_terminals(&window);
            drop(tab);
            assert!(
                weak.upgrade().is_none(),
                "replay must not retain a closed tab"
            );
            let (ticks, source) = startup_heartbeat();
            startup_wait(|| ticks.get() >= 5);
            assert!(
                session::scrollback::save(id, "incomplete output").is_err(),
                "a cancelled replay must not allow overwriting the original"
            );
            source.remove();
            window.window.close();
        },
    );
}

fn startup_closing_during_spawn_discards_late_process() {
    super::window_tests::isolated("startup_closing_during_spawn_discards_late_process", || {
        let (_app, shared) = startup_application();
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        let terminal = tab.terminal.clone();
        terminal.set_spawn_delay_for_test(std::time::Duration::from_millis(300));
        terminal.type_ahead("touch \"$HOME/closed-spawn-input\"\r");
        terminal.start_unshown(800, 600);
        let (ticks, source) = startup_heartbeat();
        startup_wait(|| ticks.get() >= 5);
        assert!(terminal.spawn_pending_for_test());
        let weak = Rc::downgrade(&tab);
        release_terminals(&window);
        drop(tab);
        assert!(weak.upgrade().is_none());
        startup_wait(|| !terminal.spawn_pending_for_test());
        assert!(
            terminal.pid().is_none(),
            "late process must not attach to a closed terminal"
        );
        assert!(
            !home_dir().join("closed-spawn-input").exists(),
            "queued commands must not run after closing"
        );
        source.remove();
        drop(terminal);
        crate::term::wait_for_shutdown();
        window.window.close();
    });
}

fn startup_superseded_resumes_do_not_strand_the_terminal() {
    super::window_tests::isolated(
        "startup_superseded_resumes_do_not_strand_the_terminal",
        || {
            let (_app, shared) = startup_application();
            startup_slow_shell(&shared);
            let window = new_window(&shared, None, true);
            let pane = current_pane(&window).unwrap();
            let tab = window.panes.borrow()[&pane].current().unwrap();
            tasks::resume_agent(
                &window,
                &tab,
                &SessionMetadata {
                    provider: "pi".into(),
                    id: "stale".into(),
                },
            );
            startup_wait(|| home_dir().join("probe-started").exists());
            // Model a report clearing the old session while its probe is running.
            tab.resume.take();
            fs::write(home_dir().join("probe-release"), "").unwrap();
            startup_wait(|| tab.terminal.pid().is_some());
            assert!(tab.terminal.widget().is_sensitive());
            assert!(
                !home_dir().join("resumed").exists(),
                "a stale command must not be typed"
            );
            window.window.close();
        },
    );
}
