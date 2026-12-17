//! Real window/session regressions: `make test-gui`.

use super::*;

macro_rules! checks {
    ($($name:ident),* $(,)?) => {
        pub(super) const CHECKS: &[(&str, fn())] = &[
            $((stringify!($name), $name)),*
        ];
    };
}

checks![
    dropped_files_insert_quoted_paths_only_into_the_target_terminal,
    agent_context_menu_filters_inactive_sessions_and_stop_keeps_terminal,
    reload_shells_refresh_environment_across_windows_and_preserve_layout,
    reload_shells_skip_jobs_agents_and_unverified_prompts,
    reload_shells_failed_launch_keeps_the_existing_shell,
    reload_shells_reread_zsh_configuration,
    persistence_corrupt_sessions_preserve_original_files,
    persistence_acknowledges_writes_only_after_completion,
    persistence_pruning_waits_for_a_successful_layout_save,
    persistence_shutdown_spinner_stays_responsive_and_handles_timeout,
    persistence_shutdown_retry_recovers_from_write_failure,
    persistence_saving_dialog_follows_theme_font_and_scale,
    persistence_shutdown_saves_plan_edits_before_the_debounce,
    persistence_shutdown_joins_inflight_plan_saves,
    persistence_shutdown_plan_conflicts_allow_cancelling_quit,
    persistence_shutdown_saves_the_task_details_plan,
    persistence_restore_failure_preserves_output_and_can_start_fresh,
    persistence_restore_timeout_can_retry_without_applying_a_late_result,
    persistence_restore_rejects_fifo_and_oversized_output,
    closed_windows_and_terminals_release_their_owners,
    reports_finish_at_newline_without_waiting_for_disconnect,
    idle_report_clients_time_out_and_connection_floods_are_bounded,
    closed_task_details_release_the_editor_and_workspace,
    switcher_popovers_are_released_and_do_not_block_window_teardown,
    switcher_lists_open_and_closed_windows_aligned,
    sidebar_names_rename_inline_and_support_commit_cancel_and_empty_input,
    inline_rename_commits_on_focus_loss_and_group_arrows_still_toggle,
    new_windows_are_saved_immediately,
    tasks_menu_items_show_their_shortcuts,
    image_paste_setting_updates_existing_and_new_terminals,
    image_paste_dispatch_is_local_and_preserves_text,
    paste_takes_what_another_program_copied_meanwhile,
    clipboard_shortcuts_respect_editable_focus_and_overrides,
    terminal_link_pointer_ownership_and_targets,
    workspace_menu_starts_a_task_in_place,
    closing_a_window_retains_its_context,
    saved_windows_open_in_place,
    starting_again_brings_back_a_saved_window,
    saved_windows_can_be_deleted,
    context_live_updates_groups_splits_tabs_and_directories,
    restart_restores_open_windows_and_retains_closed_contexts,
    numbers_count_within_the_group_and_groups_switch,
    windows_maximize_and_zoom_is_kept,
    the_agents_panel_keeps_its_width,
    the_sidebar_hides_and_stays_hidden_after_a_restart,
    main_tabs_keep_independent_splits_and_focus,
    pane_cycling_wraps_within_the_selected_main_tab,
    main_tab_drag_reorders_and_combines_live_layouts,
    pane_drag_moves_between_tabs_and_windows_without_restarting,
    layout_drop_waits_for_drag_end_and_cancellation_does_nothing,
    quick_switcher_goes_to_the_workspace_typed,
    terminal_output_comes_back_after_a_restart,
    restarts_without_typing_dont_pile_up_greetings,
    agents_resume_in_their_tabs_after_a_restart,
    agents_that_never_say_their_session_continue_the_latest,
    context_tracks_shell_directory_changes,
    agents_report_states_and_alert_until_seen,
    zoomed_panes_fill_the_workspace_until_the_layout_changes,
    closed_tabs_reopen_with_their_folder_and_output,
    typing_goes_to_every_pane_while_broadcasting,
    tabs_show_the_progress_programs_report,
    pane_headers_show_only_in_splits,
    screen_readers_get_the_lines_and_the_cursor,
    task_context_preview_and_history_work_in_real_windows,
    agent_navigation_keeps_sidebar_geometry_and_terminal_zoom,
    bash_marks_its_commands,
    browse_directory_lists_subfolders_and_cds_on_a_second_press,
    closed_workspaces_reopen_and_closed_things_survive_a_restart,
    the_plan_beside_the_terminal_is_a_live_markdown_editor,
    agents_to_start_can_be_added_edited_and_removed,
    agents_started_directly_show_in_the_agents_panel,
    agents_started_through_a_wrapper_count_as_the_agent,
    skills_commands_and_collections_are_picked_by_clicking,
];

fn dropped_files_insert_quoted_paths_only_into_the_target_terminal() {
    isolated(
        "dropped_files_insert_quoted_paths_only_into_the_target_terminal",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            let original_pane = current_pane(&state).unwrap();
            let original = current_terminal(&state).unwrap();
            split_pane(&state, &original_pane, gtk::Orientation::Horizontal);
            let target = current_terminal(&state).unwrap();
            wait_until(|| original.pid().is_some() && target.pid().is_some());
            let original_input = original.capture_input_for_test();
            let target_input = target.capture_input_for_test();
            toggle_broadcast(&state);
            let controllers = target.widget().observe_controllers();
            let drop = (0..controllers.n_items())
                .find_map(|i| {
                    controllers
                        .item(i)?
                        .downcast::<gtk::DropTarget>()
                        .ok()
                        .filter(|drop| {
                            drop.formats()
                                .is_some_and(|f| f.contains_type(gdk::FileList::static_type()))
                        })
                })
                .unwrap();
            let paths = [home_dir().join("some folder"), home_dir().join("it's.txt")];
            let files: Vec<_> = paths.iter().map(gio::File::for_path).collect();
            let list = gdk::FileList::from_array(&files);
            let value = glib::BoxedValue(list.to_value());
            assert!(drop.emit_by_name::<bool>("drop", &[&value, &0.0f64, &0.0f64]));
            let expected = format!(
                "'{}' '{}' ",
                paths[0].display(),
                paths[1].to_str().unwrap().replace('\'', "'\\''")
            );
            assert_eq!(*target_input.borrow(), expected.as_bytes());
            assert!(
                original_input.borrow().is_empty(),
                "file drops must not broadcast"
            );
            assert!(
                !target_input.borrow().contains(&b'\r'),
                "drop must not press Enter"
            );
            target_input.borrow_mut().clear();
            let remote =
                gdk::FileList::from_array(&[gio::File::for_uri("https://example.com/file")]);
            let value = glib::BoxedValue(remote.to_value());
            assert!(!drop.emit_by_name::<bool>("drop", &[&value, &0.0f64, &0.0f64]));
            assert!(target_input.borrow().is_empty());
            state.window.close();
        },
    );
}

fn agent_context_menu_filters_inactive_sessions_and_stop_keeps_terminal() {
    isolated(
        "agent_context_menu_filters_inactive_sessions_and_stop_keeps_terminal",
        || {
            fn session_filter(root: &gtk::Widget) -> Option<gtk::DropDown> {
                if let Some(dropdown) = root.downcast_ref::<gtk::DropDown>()
                    && dropdown
                        .model()
                        .and_downcast::<gtk::StringList>()
                        .is_some_and(|model| model.string(0).as_deref() == Some("Active sessions"))
                {
                    return Some(dropdown.clone());
                }
                let mut child = root.first_child();
                while let Some(widget) = child {
                    if let Some(found) = session_filter(&widget) {
                        return Some(found);
                    }
                    child = widget.next_sibling();
                }
                None
            }
            let (_app, shared) = application();
            shared.settings.borrow_mut().agents = Some("sleep".into());
            let state = new_window(&shared, None, true);
            let pane = new_command_main_tab(
                &state,
                &home_dir(),
                vec!["/bin/sleep".into(), "60".into()],
                &[],
            )
            .unwrap();
            let tab = state.panes.borrow()[&pane].current().unwrap();
            wait_until(|| {
                panel::sorted_agents(&shared)
                    .iter()
                    .any(|(t, _)| t.id == tab.id)
            });
            panel::refresh(&shared);
            let pid = tab.terminal.pid();
            let filter = session_filter(state.agents.panel.upcast_ref()).unwrap();
            let row = state.agents.list.row_at_index(0).unwrap();
            row.activate_action("agent-session.inactive", None).unwrap();
            assert!(tab.agent_inactive.get());
            assert_eq!(
                tab.terminal.pid(),
                pid,
                "inactivation must not stop the process"
            );
            assert!(state.agents.list.row_at_index(0).is_none());
            let layout = snapshot_layout(&state, pane.upcast_ref()).unwrap();
            assert!(
                matches!(layout, Layout::Pane { inactive_agents, .. } if inactive_agents == [tab.id])
            );
            filter.set_selected(1);
            let row = state.agents.list.row_at_index(0).unwrap();
            filter.set_selected(2);
            assert!(state.agents.list.row_at_index(0).is_some());
            row.activate_action("agent-session.inactive", None).unwrap();
            assert!(!tab.agent_inactive.get());
            filter.set_selected(0);
            assert!(state.agents.list.row_at_index(0).is_some());
            let target = tab.terminal.agent_stop_target().unwrap();
            tab.terminal
                .stop_agent(
                    target,
                    vec!["/bin/sh".into()],
                    &home_dir(),
                    panel::tab_env(tab.id),
                )
                .unwrap();
            wait_until(|| tab.terminal.pid().is_some() && tab.terminal.pid() != pid);
            assert_eq!(state.panes.borrow()[&pane].current().unwrap().id, tab.id);
            assert!(tab.terminal.export(40).contains("agent stopped"));
            tab.terminal.type_ahead("printf 'after-%s\\n' stop\r");
            wait_until(|| tab.terminal.export(40).contains("after-stop"));
            state.window.close();
        },
    );
}

fn reload_test_shell(shared: &Rc<Shared>) {
    fs::write(
        home_dir().join(".bashrc"),
        "export SOI_RELOAD_VALUE=$(cat \"$HOME/reload-value\")\nPS1='reload-ready> '\n",
    )
    .unwrap();
    fs::write(home_dir().join("reload-value"), "before").unwrap();
    let mut settings = shared.settings.borrow_mut();
    settings.shell = Some("/bin/bash".into());
    settings.shell_integration = Some(true);
}

fn reload_test_tab(state: &App) -> Rc<Tab> {
    let pane = current_pane(state).unwrap();
    let tab = state.panes.borrow()[&pane].current().unwrap();
    wait_until(|| {
        tab.terminal.export(20).contains("reload-ready>")
            && tab
                .terminal
                .pid()
                .is_some_and(|pid| crate::platform::current().shell_is_idle(pid, "bash"))
    });
    tab
}

fn reload_once(terminal: &TermView) -> Result<bool, String> {
    let result = Rc::new(RefCell::new(None));
    let output = result.clone();
    let terminal = terminal.clone();
    glib::spawn_future_local(async move {
        output.replace(Some(terminal.reload_shell().await));
    });
    wait_until(|| result.borrow().is_some());
    result.take().unwrap()
}

fn reload_shells_refresh_environment_across_windows_and_preserve_layout() {
    isolated(
        "reload_shells_refresh_environment_across_windows_and_preserve_layout",
        || {
            let (_app, shared) = application();
            reload_test_shell(&shared);
            let first = new_window(&shared, None, true);
            let original = reload_test_tab(&first);
            let project = home_dir().join("project");
            fs::create_dir(&project).unwrap();
            original
                .terminal
                .type_ahead("cd \"$HOME/project\"; echo original-output\r");
            wait_until(|| {
                original
                    .terminal
                    .export(20)
                    .contains("\r\noriginal-output\r\n")
            });
            let pane = current_pane(&first).unwrap();
            split_pane(&first, &pane, gtk::Orientation::Horizontal);
            let split = reload_test_tab(&first);
            let second = new_window(&shared, None, true);
            let other = reload_test_tab(&second);
            let tabs = [original.clone(), split.clone(), other.clone()];
            let old: Vec<_> = tabs.iter().map(|t| t.terminal.pid()).collect();
            let ids: Vec<_> = tabs.iter().map(|t| t.id).collect();
            fs::write(home_dir().join("reload-value"), "after").unwrap();
            first
                .window
                .lookup_action("reload-shells")
                .unwrap()
                .activate(None);
            assert!(
                !first
                    .window
                    .lookup_action("reload-shells")
                    .unwrap()
                    .is_enabled()
            );
            // A repeated shortcut while the operation is pending is a no-op.
            actions::run_action(&second, "reload-shells");
            wait_until(|| {
                first
                    .window
                    .lookup_action("reload-shells")
                    .unwrap()
                    .is_enabled()
            });
            for (tab, pid) in tabs.iter().zip(old) {
                assert_ne!(tab.terminal.pid(), pid);
                assert_eq!(shared.tabs.borrow()[&tab.id].upgrade().unwrap().id, tab.id);
                tab.terminal
                    .type_ahead("printf 'env-value:%s\\n' \"$SOI_RELOAD_VALUE\"\r");
                wait_until(|| tab.terminal.export(40).contains("env-value:after"));
            }
            assert_eq!(ids, tabs.iter().map(|t| t.id).collect::<Vec<_>>());
            assert_eq!(first.panes.borrow().len(), 2);
            assert_eq!(
                crate::platform::current().process_cwd(original.terminal.pid().unwrap()),
                Some(project)
            );
            assert!(original.terminal.export(60).contains("original-output"));
            // A second reload must not let the previous reader close the tab.
            wait_until(|| {
                crate::platform::current().shell_is_idle(original.terminal.pid().unwrap(), "bash")
            });
            assert_eq!(reload_once(&original.terminal), Ok(true));
            wait_until(|| {
                original
                    .terminal
                    .export(60)
                    .matches("shell reloaded")
                    .count()
                    == 2
            });
            original.terminal.type_ahead("echo still-alive\r");
            wait_until(|| original.terminal.export(60).contains("\r\nstill-alive\r\n"));
            first.close_confirmed.set(true);
            second.close_confirmed.set(true);
            second.window.close();
            first.window.close();
        },
    );
}

fn reload_shells_skip_jobs_agents_and_unverified_prompts() {
    isolated(
        "reload_shells_skip_jobs_agents_and_unverified_prompts",
        || {
            let (_app, shared) = application();
            reload_test_shell(&shared);
            let state = new_window(&shared, None, true);
            let tab = reload_test_tab(&state);
            let pid = tab.terminal.pid();
            tab.terminal.type_ahead("sleep 60 & echo job-started\r");
            wait_until(|| tab.terminal.export(30).contains("\r\njob-started\r\n"));
            assert_eq!(reload_once(&tab.terminal), Ok(false));
            assert_eq!(tab.terminal.pid(), pid);
            tab.terminal.type_ahead("kill %1; wait; echo job-ended\r");
            wait_until(|| tab.terminal.export(30).contains("\r\njob-ended\r\n"));
            wait_until(|| crate::platform::current().shell_is_idle(pid.unwrap(), "bash"));
            tab.terminal.type_ahead("sleep 60\r");
            wait_until(|| tab.terminal.running_program().is_some());
            assert_eq!(reload_once(&tab.terminal), Ok(false));
            assert_eq!(tab.terminal.pid(), pid);
            tab.terminal.type_ahead("\x03");
            wait_until(|| crate::platform::current().shell_is_idle(pid.unwrap(), "bash"));
            tab.terminal.type_ahead("read answer\r");
            wait_until(|| tab.terminal.export(30).contains("read answer"));
            assert_eq!(
                reload_once(&tab.terminal),
                Ok(false),
                "a builtin is not a prompt"
            );
            tab.terminal.type_ahead("\x03");
            // Direct programs are never treated as shells even if they emit marks.
            tab.terminal.set_program("agent");
            assert_eq!(reload_once(&tab.terminal), Ok(false));
            shared.settings.borrow_mut().shell = Some("/bin/sh".into());
            let unknown = new_window(&shared, None, true);
            let terminal = current_terminal(&unknown).unwrap();
            wait_until(|| terminal.pid().is_some());
            assert_eq!(reload_once(&terminal), Ok(false));
            unknown.close_confirmed.set(true);
            state.close_confirmed.set(true);
            unknown.window.close();
            state.window.close();
        },
    );
}

fn reload_shells_failed_launch_keeps_the_existing_shell() {
    isolated(
        "reload_shells_failed_launch_keeps_the_existing_shell",
        || {
            let (_app, shared) = application();
            reload_test_shell(&shared);
            let dir = home_dir().join("bin");
            fs::create_dir(&dir).unwrap();
            let bash = dir.join("bash");
            std::os::unix::fs::symlink("/bin/bash", &bash).unwrap();
            shared.settings.borrow_mut().shell = Some(bash.to_string_lossy().into_owned());
            let state = new_window(&shared, None, true);
            let tab = reload_test_tab(&state);
            let pid = tab.terminal.pid();
            fs::remove_file(&bash).unwrap();
            assert!(reload_once(&tab.terminal).is_err());
            assert_eq!(tab.terminal.pid(), pid);
            assert!(tab.terminal.widget().is_sensitive());
            tab.terminal.type_ahead("echo recovered-shell\r");
            wait_until(|| tab.terminal.export(30).contains("\r\nrecovered-shell\r\n"));
            state.window.close();
        },
    );
}

fn reload_shells_reread_zsh_configuration() {
    isolated("reload_shells_reread_zsh_configuration", || {
        if !Path::new("/bin/zsh").exists() {
            println!("zsh check skipped: /bin/zsh is not installed");
            return;
        }
        let (_app, shared) = application();
        fs::write(home_dir().join("reload-value"), "before").unwrap();
        fs::write(
            home_dir().join(".zshrc"),
            "export SOI_RELOAD_VALUE=$(cat \"$HOME/reload-value\")\nPS1='zsh-ready> '\n",
        )
        .unwrap();
        shared.settings.borrow_mut().shell = Some("/bin/zsh -l".into());
        let state = new_window(&shared, None, true);
        let terminal = current_terminal(&state).unwrap();
        wait_until(|| terminal.export(20).contains("zsh-ready>"));
        wait_until(|| {
            terminal
                .pid()
                .is_some_and(|pid| crate::platform::current().shell_is_idle(pid, "zsh"))
        });
        let pid = terminal.pid();
        fs::write(home_dir().join("reload-value"), "after").unwrap();
        assert_eq!(reload_once(&terminal), Ok(true));
        assert_ne!(terminal.pid(), pid);
        terminal.type_ahead("printf 'zsh-env:%s\\n' \"$SOI_RELOAD_VALUE\"\r");
        wait_until(|| terminal.export(30).contains("zsh-env:after"));
        wait_until(|| crate::platform::current().shell_is_idle(terminal.pid().unwrap(), "zsh"));
        assert_eq!(
            reload_once(&terminal),
            Ok(true),
            "shell integration survives reload"
        );
        state.window.close();
    });
}

fn workspace_with_plan(shared: &Rc<Shared>) -> (App, Rc<WorkspaceUi>, PathBuf) {
    let state = new_window(shared, None, true);
    let ws = active_workspace(&state).unwrap();
    let path = home_dir().join("shutdown-plan.md");
    fs::write(&path, "# Original plan\n").unwrap();
    let mut task = crate::tasks::TaskContext::new("Plan shutdown test".into(), ws.root_dir.clone());
    task.plan = Some(path.clone());
    ws.task.replace(Some(task));
    (state, ws, path)
}

fn persistence_shutdown_saves_plan_edits_before_the_debounce() {
    isolated(
        "persistence_shutdown_saves_plan_edits_before_the_debounce",
        || {
            let (_app, shared) = application();
            let (state, ws, path) = workspace_with_plan(&shared);
            preview::toggle_for(&state, &ws);
            let plan = ws.plan_panel.borrow().clone().unwrap();
            wait_until(|| plan.text() == "# Original plan\n");
            plan.buffer().set_text("# Just typed before quitting\n");
            save_and_quit(&shared);
            wait_until(|| state.closing.get());
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                "# Just typed before quitting\n"
            );
        },
    );
}

fn persistence_shutdown_joins_inflight_plan_saves() {
    isolated("persistence_shutdown_joins_inflight_plan_saves", || {
        let (_app, shared) = application();
        let (state, ws, path) = workspace_with_plan(&shared);
        preview::toggle_for(&state, &ws);
        let plan = ws.plan_panel.borrow().clone().unwrap();
        wait_until(|| plan.text() == "# Original plan\n");
        plan.buffer().set_text("# First revision\n");
        assert_eq!(
            plan.key(gdk::Key::s, gdk::ModifierType::CONTROL_MASK),
            glib::Propagation::Stop
        );
        // Do not run the main loop between starting the save and editing: its
        // completion callback is necessarily still pending at shutdown.
        plan.buffer().set_text("# Latest revision\n");
        save_and_quit(&shared);
        wait_until(|| state.closing.get());
        assert_eq!(fs::read_to_string(path).unwrap(), "# Latest revision\n");
    });
}

fn persistence_shutdown_plan_conflicts_allow_cancelling_quit() {
    isolated(
        "persistence_shutdown_plan_conflicts_allow_cancelling_quit",
        || {
            let (_app, shared) = application();
            let (state, ws, path) = workspace_with_plan(&shared);
            preview::toggle_for(&state, &ws);
            let plan = ws.plan_panel.borrow().clone().unwrap();
            wait_until(|| plan.text() == "# Original plan\n");
            plan.buffer().set_text("# My unsaved edits\n");
            fs::write(&path, "# An agent's external edit\n").unwrap();
            save_and_quit(&shared);
            let dialog = saving_dialog();
            let cancel = saving_button(&dialog, "Cancel quitting");
            wait_until(|| cancel.is_visible());
            assert!(!state.closing.get());
            assert_eq!(plan.text(), "# My unsaved edits\n");
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                "# An agent's external edit\n"
            );
            cancel.emit_clicked();
            assert!(!shared.shutting_down.get());
            assert!(state.window.child().unwrap().is_sensitive());
            assert_eq!(plan.text(), "# My unsaved edits\n");
            state.window.destroy();
        },
    );
}

fn persistence_shutdown_saves_the_task_details_plan() {
    isolated("persistence_shutdown_saves_the_task_details_plan", || {
        let (_app, shared) = application();
        let (state, _ws, path) = workspace_with_plan(&shared);
        task_view::open(&state);
        let view = shared.task_views.borrow()[0].upgrade().unwrap();
        let find_editor = || {
            panel::find_descendant(view.window.upcast_ref(), &|widget| {
                widget
                    .downcast_ref::<gtk::TextView>()
                    .is_some_and(|editor| {
                        let buffer = editor.buffer();
                        buffer.text(&buffer.start_iter(), &buffer.end_iter(), false)
                            == "# Original plan\n"
                    })
            })
        };
        wait_until(|| find_editor().is_some());
        let editor = find_editor().unwrap().downcast::<gtk::TextView>().unwrap();
        editor.buffer().set_text("# Edited in Task details\n");
        save_and_quit(&shared);
        wait_until(|| state.closing.get());
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "# Edited in Task details\n"
        );
    });
}

fn restore_dialog() -> Option<gtk::Window> {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|window| {
            panel::find_descendant(window.upcast_ref(), &|widget| {
                widget.downcast_ref::<gtk::Button>().is_some_and(|button| {
                    button.label().as_deref() == Some("Start fresh (keep saved output)")
                })
            })
            .is_some()
        })
}

fn persistence_restore_rejects_fifo_and_oversized_output() {
    isolated(
        "persistence_restore_rejects_fifo_and_oversized_output",
        || {
            use std::os::unix::ffi::OsStrExt;
            let directory = crate::dirs::state_home().join("soi/scrollback-dev");
            fs::create_dir_all(&directory).unwrap();
            let oversized = Uuid::new_v4();
            let path = directory.join(format!("{oversized}.txt"));
            let length = 16 * 1024 * 1024 + 1;
            fs::File::create(&path).unwrap().set_len(length).unwrap();
            assert_eq!(
                session::scrollback::load(oversized).unwrap_err().kind(),
                std::io::ErrorKind::InvalidData
            );
            assert_eq!(fs::metadata(path).unwrap().len(), length);
            let fifo = Uuid::new_v4();
            let path = directory.join(format!("{fifo}.txt"));
            let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
            // SAFETY: name owns the terminated path for the duration of the call.
            assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
            let started = std::time::Instant::now();
            assert_eq!(
                session::scrollback::load(fifo).unwrap_err().kind(),
                std::io::ErrorKind::InvalidInput
            );
            assert!(started.elapsed() < std::time::Duration::from_secs(1));
        },
    );
}

fn persistence_restore_failure_preserves_output_and_can_start_fresh() {
    isolated(
        "persistence_restore_failure_preserves_output_and_can_start_fresh",
        || {
            let (_app, shared) = application();
            let id = Uuid::new_v4();
            let path = crate::dirs::state_home().join(format!("soi/scrollback-dev/{id}.txt"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"original\xffoutput").unwrap();
            let mut ws = Workspace::new(home_dir());
            if let Layout::Pane { ids, .. } = &mut ws.tabs[0].layout {
                ids.push(id);
            }
            let state = new_window(
                &shared,
                Some(&WindowSession {
                    sidebar: vec![Entry::Workspace(ws)],
                    ..Default::default()
                }),
                true,
            );
            let tab = state
                .panes
                .borrow()
                .values()
                .next()
                .unwrap()
                .current()
                .unwrap();
            wait_until(|| restore_dialog().is_some());
            assert!(tab.terminal.pid().is_none());
            saving_button(
                &restore_dialog().unwrap(),
                "Start fresh (keep saved output)",
            )
            .emit_clicked();
            wait_until(|| tab.terminal.pid().is_some());
            assert!(tab.terminal.widget().is_sensitive());
            assert!(session::scrollback::save(id, "replacement").is_err());
            assert_eq!(fs::read(path).unwrap(), b"original\xffoutput");
            state.window.destroy();
        },
    );
}

fn persistence_restore_timeout_can_retry_without_applying_a_late_result() {
    isolated(
        "persistence_restore_timeout_can_retry_without_applying_a_late_result",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            let tab = state
                .panes
                .borrow()
                .values()
                .next()
                .unwrap()
                .current()
                .unwrap();
            let path = crate::dirs::state_home().join(format!("soi/scrollback-dev/{}.txt", tab.id));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "saved before the stalled read\r\n").unwrap();
            let (send, receive) = async_channel::bounded(1);
            restore_output_with(
                &shared,
                &tab,
                async move { receive.recv().await.map_err(|_| "read stopped".into()) },
                std::time::Duration::from_millis(20),
            );
            wait_until(|| restore_dialog().is_some());
            assert!(session::scrollback::save(tab.id, "replacement").is_err());
            assert!(
                send.try_send(Some("late output must not appear".into()))
                    .is_err()
            );
            saving_button(&restore_dialog().unwrap(), "Retry").emit_clicked();
            wait_until(|| tab.terminal.pid().is_some());
            assert!(
                tab.terminal
                    .export(20)
                    .contains("saved before the stalled read")
            );
            assert!(
                !tab.terminal
                    .export(20)
                    .contains("late output must not appear")
            );
            let receipt = session::scrollback::save(tab.id, "accepted after retry").unwrap();
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            assert_eq!(receipt.status(), crate::dirs::SaveStatus::Saved);
            assert_eq!(fs::read_to_string(path).unwrap(), "accepted after retry");
            state.window.destroy();
        },
    );
}

fn persistence_corrupt_sessions_preserve_original_files() {
    isolated(
        "persistence_corrupt_sessions_preserve_original_files",
        || {
            let state = crate::dirs::state_home().join("soi");
            let output = state
                .join("scrollback-dev")
                .join(format!("{}.txt", Uuid::new_v4()));
            fs::create_dir_all(output.parent().unwrap()).unwrap();
            let session = state.join("session-dev.json");
            fs::write(&session, "{broken session").unwrap();
            fs::write(&output, "recoverable output").unwrap();
            let (_app, shared) = application();
            assert!(shared.recovery_error.is_some());
            let window = new_window(&shared, None, true);
            save_all(&shared);
            save_output(&shared, &shared.windows());
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            assert_eq!(fs::read_to_string(session).unwrap(), "{broken session");
            assert_eq!(fs::read_to_string(output).unwrap(), "recoverable output");
            assert!(shared.session_save.borrow().is_none());
            window.window.destroy();
        },
    );
}

fn persistence_acknowledges_writes_only_after_completion() {
    isolated(
        "persistence_acknowledges_writes_only_after_completion",
        || {
            let (_app, shared) = application();
            let (release, wait) = std::sync::mpsc::channel();
            crate::dirs::write_later(move || {
                let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
            });
            let window = new_window(&shared, None, true);
            let pending = shared.session_save.borrow().as_ref().unwrap().1.clone();
            assert!(shared.session_dirty.get());
            assert_eq!(pending.status(), crate::dirs::SaveStatus::Pending);
            // Opening/reading state cannot wait for the deliberately blocked writer.
            assert_eq!(Session::load().windows[0].id, window.id.get());
            let tab = window
                .panes
                .borrow()
                .values()
                .next()
                .unwrap()
                .current()
                .unwrap();
            tab.saved_output.set(u64::MAX);
            save_output(&shared, &shared.windows());
            assert_eq!(tab.saved_output.get(), u64::MAX);
            release.send(()).unwrap();
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            save_all(&shared);
            save_output(&shared, &shared.windows());
            assert!(!shared.session_dirty.get());
            assert_eq!(pending.status(), crate::dirs::SaveStatus::Saved);
            assert_eq!(tab.saved_output.get(), tab.terminal.output_serial());
            window.window.destroy();
        },
    );
}

fn saving_dialog() -> gtk::Window {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.title().as_deref() == Some("Saving Soi"))
        .unwrap()
}

fn persistence_saving_dialog_follows_theme_font_and_scale() {
    isolated(
        "persistence_saving_dialog_follows_theme_font_and_scale",
        || {
            let (_app, shared) = application();
            shared.settings.borrow_mut().app_font = Some("Monospace 13".into());
            apply_settings(&shared);
            let window = new_window(&shared, None, true);
            let (release, wait) = std::sync::mpsc::channel();
            crate::dirs::write_later(move || {
                let _ = wait.recv_timeout(std::time::Duration::from_secs(15));
            });
            save_and_quit(&shared);
            let dialog = saving_dialog();
            assert!(dialog.has_css_class("soi-tools"));
            assert!(dialog.has_css_class("soi-saving"));
            let label = panel::find_descendant(dialog.upcast_ref(), &|w| w.is::<gtk::Label>())
                .unwrap()
                .downcast::<gtk::Label>()
                .unwrap();
            let spinner = panel::find_descendant(dialog.upcast_ref(), &|w| w.is::<gtk::Spinner>())
                .unwrap()
                .downcast::<gtk::Spinner>()
                .unwrap();
            let retry = saving_button(&dialog, "Retry");
            let discard = saving_button(&dialog, "Quit without saving");
            // A short line lets us measure rendered font scaling independently
            // of wrapping as the dialog's width changes.
            label.set_label("Saving…");
            let matches = |actual: gdk::RGBA, expected: gdk::RGBA| {
                (actual.red() - expected.red()).abs() < 0.01
                    && (actual.green() - expected.green()).abs() < 0.01
                    && (actual.blue() - expected.blue()).abs() < 0.01
            };
            // Exercise restyling of the same live dialog, not just its CSS class.
            let mut unscaled_height = None;
            for scheme in ["builtin:Nord", "builtin:Catppuccin Latte"] {
                let theme = crate::theme::named_scheme(scheme).unwrap();
                let foreground = theme.foreground();
                let accent = theme.ansi_colors()[4];
                shared.theme.replace(theme);
                shared.settings.borrow_mut().ui_scale = Some(1.0);
                apply_colors(&shared);
                wait_until(|| {
                    dialog.is_mapped()
                        && matches(label.color(), foreground)
                        && matches(spinner.color(), accent)
                        && unscaled_height
                            .is_none_or(|height| label.layout().pixel_size().1 == height)
                });
                assert!(matches(retry.color(), foreground));
                assert!(matches(discard.color(), foreground));
                let font = label.pango_context().font_description().unwrap();
                assert_eq!(font.family(), app_font().family());
                let normal_height = label.layout().pixel_size().1;
                unscaled_height = Some(normal_height);
                shared.settings.borrow_mut().ui_scale = Some(1.5);
                apply_colors(&shared);
                wait_until(|| {
                    let scaled_height = label.layout().pixel_size().1;
                    (f64::from(scaled_height) / f64::from(normal_height) - 1.5).abs() < 0.1
                });
                assert_eq!(
                    label.pango_context().font_description().unwrap().family(),
                    font.family()
                );
            }
            release.send(()).unwrap();
            // Whether saving already finished or reached its deadline, the test
            // leaves no live windows or blocked writer behind.
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            finish_shutdown(&shared, &dialog);
            assert!(window.closing.get());
        },
    );
}

fn persistence_pruning_waits_for_a_successful_layout_save() {
    isolated(
        "persistence_pruning_waits_for_a_successful_layout_save",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            let output_id = Uuid::new_v4();
            let closed_id = Uuid::new_v4();
            let mut workspace = Workspace::new(home_dir());
            if let Layout::Pane { ids, .. } = &mut workspace.tabs[0].layout {
                ids.push(output_id);
            }
            shared.session.borrow_mut().windows.push(WindowSession {
                id: closed_id,
                closed: true,
                sidebar: vec![Entry::Workspace(workspace)],
                ..Default::default()
            });
            shared.session_dirty.set(true);
            save_all(&shared);
            session::scrollback::save(output_id, "still referenced on disk").unwrap();
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            acknowledge_session(&shared);
            let state = crate::dirs::state_home().join("soi");
            let path = state.join("session-dev.json");
            let backup = state.join("session-backup.json");
            fs::rename(&path, &backup).unwrap();
            fs::create_dir(&path).unwrap();
            shared
                .session
                .borrow_mut()
                .windows
                .retain(|context| context.id != closed_id);
            shared.session_dirty.set(true);
            save_all(&shared);
            save_output(&shared, &shared.windows());
            assert!(crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).is_err());
            assert_eq!(
                session::scrollback::load(output_id).unwrap().as_deref(),
                Some("still referenced on disk")
            );
            fs::remove_dir(&path).unwrap();
            fs::rename(&backup, &path).unwrap();
            crate::dirs::retry_pending(true);
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            acknowledge_session(&shared);
            save_output(&shared, &shared.windows());
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            assert!(session::scrollback::load(output_id).unwrap().is_none());
            window.window.destroy();
        },
    );
}

fn saving_button(dialog: &gtk::Window, label: &str) -> gtk::Button {
    panel::find_descendant(dialog.upcast_ref(), &|w| {
        w.downcast_ref::<gtk::Button>()
            .is_some_and(|button| button.label().as_deref() == Some(label))
    })
    .unwrap()
    .downcast()
    .unwrap()
}

fn persistence_shutdown_spinner_stays_responsive_and_handles_timeout() {
    isolated(
        "persistence_shutdown_spinner_stays_responsive_and_handles_timeout",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            let (release, wait) = std::sync::mpsc::channel();
            crate::dirs::write_later(move || {
                let _ = wait.recv_timeout(std::time::Duration::from_secs(15));
            });
            // The last native window's close button must use the saving flow too.
            window.window.close();
            assert!(shared.shutting_down.get());
            let dialog = saving_dialog();
            let spinner = panel::find_descendant(dialog.upcast_ref(), &|w| w.is::<gtk::Spinner>())
                .unwrap()
                .downcast::<gtk::Spinner>()
                .unwrap();
            assert!(spinner.is_spinning());
            let discard = saving_button(&dialog, "Quit without saving");
            assert!(!discard.is_visible());
            save_and_quit(&shared);
            assert_eq!(
                saving_dialog(),
                dialog,
                "duplicate quits reuse the same flow"
            );
            let alive = Rc::new(Cell::new(false));
            let tick = alive.clone();
            glib::idle_add_local_once(move || tick.set(true));
            wait_until(|| alive.get());
            wait_until_for(std::time::Duration::from_secs(8), || discard.is_visible());
            assert!(!spinner.is_spinning());
            assert!(saving_button(&dialog, "Retry").is_visible());
            assert!(!window.closing.get(), "timeout must not silently quit");
            discard.emit_clicked();
            assert!(window.closing.get());
            release.send(()).unwrap();
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
        },
    );
}

fn persistence_shutdown_retry_recovers_from_write_failure() {
    isolated(
        "persistence_shutdown_retry_recovers_from_write_failure",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            crate::dirs::flush_timeout(std::time::Duration::from_secs(2)).unwrap();
            // A regular file as an ancestor gives a deterministic I/O failure,
            // without relying on this machine's permissions or free disk space.
            let blocked = home_dir().join("blocked");
            fs::write(&blocked, "not a directory").unwrap();
            crate::dirs::save_later(
                blocked.join("output"),
                Some((b"retained".to_vec(), 0o600)),
                "test",
            );
            save_and_quit(&shared);
            let dialog = saving_dialog();
            let retry = saving_button(&dialog, "Retry");
            wait_until(|| retry.is_visible());
            assert!(!window.closing.get());
            fs::remove_file(&blocked).unwrap();
            retry.emit_clicked();
            wait_until(|| window.closing.get());
            assert_eq!(fs::read(blocked.join("output")).unwrap(), b"retained");
            assert!(!dialog.is_visible());
        },
    );
}

fn closed_windows_and_terminals_release_their_owners() {
    isolated("closed_windows_and_terminals_release_their_owners", || {
        let (_app, shared) = application();
        let first = new_window(&shared, None, true);
        for _ in 0..5 {
            let state = new_window(&shared, None, true);
            let weak = Rc::downgrade(&state);
            let window = state.window.downgrade();
            let tabs: Vec<_> = state
                .panes
                .borrow()
                .values()
                .flat_map(|pane| {
                    pane.tabs
                        .borrow()
                        .iter()
                        .map(Rc::downgrade)
                        .collect::<Vec<_>>()
                })
                .collect();
            assert!(!tabs.is_empty());
            state.close_confirmed.set(true);
            state.window.close();
            drop(state);
            wait_until(|| weak.upgrade().is_none());
            assert!(weak.upgrade().is_none(), "closed window retains its State");
            assert!(
                window.upgrade().is_none(),
                "closed window object is retained"
            );
            assert!(
                tabs.iter().all(|tab| tab.upgrade().is_none()),
                "closed tabs remain alive"
            );
        }
        first.close_confirmed.set(true);
        first.window.close();
    });
}

fn switcher_popovers_are_released_and_do_not_block_window_teardown() {
    isolated(
        "switcher_popovers_are_released_and_do_not_block_window_teardown",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            for _ in 0..3 {
                switcher::open(&state);
                let popover =
                    panel::find_descendant(state.stack.upcast_ref(), &|w| w.is::<gtk::Popover>())
                        .unwrap()
                        .downcast::<gtk::Popover>()
                        .unwrap();
                let weak = popover.downgrade();
                wait_until(|| popover.is_mapped());
                popover.popdown();
                drop(popover);
                wait_until(|| weak.upgrade().is_none());
            }
            switcher::open(&state);
            let weak = Rc::downgrade(&state);
            state.close_confirmed.set(true);
            state.window.close();
            drop(state);
            wait_until(|| weak.upgrade().is_none());
        },
    );
}

fn reports_finish_at_newline_without_waiting_for_disconnect() {
    isolated(
        "reports_finish_at_newline_without_waiting_for_disconnect",
        || {
            use std::io::Write;
            let (_app, shared) = application();
            panel::listen(&shared);
            let state = new_window(&shared, None, true);
            let tab = state
                .panes
                .borrow()
                .values()
                .next()
                .unwrap()
                .current()
                .unwrap();
            let mut socket =
                std::os::unix::net::UnixStream::connect(crate::agents::socket_path().unwrap())
                    .unwrap();
            writeln!(
                socket,
                r#"{{"tab":"{}","state":"input","message":"newline report"}}"#,
                tab.id
            )
            .unwrap();
            wait_until(|| tab.agent.borrow().message == "newline report");
            drop(socket);
            state.close_confirmed.set(true);
            state.window.close();
        },
    );
}

fn idle_report_clients_time_out_and_connection_floods_are_bounded() {
    isolated(
        "idle_report_clients_time_out_and_connection_floods_are_bounded",
        || {
            use std::io::{Read, Write};
            use std::os::unix::net::UnixStream;
            let (_app, shared) = application();
            panel::listen(&shared);
            let path = crate::agents::socket_path().unwrap();
            let state = new_window(&shared, None, true);
            let tab = state
                .panes
                .borrow()
                .values()
                .next()
                .unwrap()
                .current()
                .unwrap();
            let closed = |socket: &mut UnixStream| match socket.read(&mut [0u8; 1]) {
                Ok(0) => true,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe
                    ) =>
                {
                    true
                }
                _ => false,
            };
            let mut idle = UnixStream::connect(&path).unwrap();
            idle.set_nonblocking(true).unwrap();
            wait_until(|| closed(&mut idle));
            let context = glib::MainContext::default();
            let mut clients = Vec::new();
            for _ in 0..32 {
                clients.push(UnixStream::connect(&path).unwrap());
                for _ in 0..100 {
                    if !context.pending() {
                        break;
                    }
                    context.iteration(false);
                }
            }
            let mut excess = UnixStream::connect(&path).unwrap();
            writeln!(
                excess,
                r#"{{"tab":"{}","state":"input","message":"must reject excess"}}"#,
                tab.id
            )
            .unwrap();
            excess.set_nonblocking(true).unwrap();
            wait_until(|| closed(&mut excess));
            assert_ne!(tab.agent.borrow().message, "must reject excess");
            drop(clients);
            // Listener lifetime follows Shared, rather than a forgotten reference.
            shared.report_listener.take();
            assert!(UnixStream::connect(&path).is_err());
            state.close_confirmed.set(true);
            state.window.close();
        },
    );
}

fn closed_task_details_release_the_editor_and_workspace() {
    isolated(
        "closed_task_details_release_the_editor_and_workspace",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            let ws = active_workspace(&state).unwrap();
            ws.task.replace(Some(crate::tasks::TaskContext::new(
                "Memory check".into(),
                ws.root_dir.clone(),
            )));
            let weak_ws = Rc::downgrade(&ws);
            task_view::open(&state);
            let name = format!("task-view-{}", state.active.get().unwrap());
            let window = gtk::Window::list_toplevels()
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Window>().ok())
                .find(|w| w.widget_name() == name)
                .unwrap();
            let weak_window = window.downgrade();
            window.close();
            drop(window);
            wait_until(|| weak_window.upgrade().is_none());
            drop(ws);
            state.close_confirmed.set(true);
            state.window.close();
            drop(state);
            wait_until(|| weak_ws.upgrade().is_none());
        },
    );
}

// Run actual GTK window/session lifecycles in a child with its own home
// and state directory, so tests cannot overwrite the user's session.
pub(super) fn isolated(name: &str, test: impl FnOnce()) {
    if std::env::var_os("SOI_WINDOW_TEST_CHILD").is_some() {
        test();
        // Last-window close is asynchronous now. Let its production save flow
        // finish before this child process exits; otherwise surviving shells
        // can recreate history files while the parent removes the fixture.
        if gtk::is_initialized() {
            let saving = || {
                gtk::Window::list_toplevels().iter().any(|widget| {
                    widget.downcast_ref::<gtk::Window>().is_some_and(|window| {
                        window.is_visible() && window.title().as_deref() == Some("Saving Soi")
                    })
                })
            };
            if saving() {
                wait_until_for(std::time::Duration::from_secs(7), || !saving());
                crate::term::wait_for_shutdown();
            }
        }
        return;
    }
    // Keep Unix socket paths short on macOS (sockaddr_un has 104 bytes).
    let root = std::env::temp_dir().join(format!(
        "soi-ui-{}",
        &Uuid::new_v4().simple().to_string()[..8]
    ));
    fs::create_dir(&root).unwrap();
    // libproc returns physical paths: /var is /private/var on macOS.
    let root = root.canonicalize().unwrap();
    fs::create_dir(root.join("run")).unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name])
        .env("SOI_WINDOW_TEST_CHILD", "1")
        .env("SOI_DEV", "1")
        .env("HOME", &root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        // macOS uses TMPDIR for the agent socket, not XDG_RUNTIME_DIR.
        .env("TMPDIR", root.join("run"))
        .env("SHELL", "/bin/sh")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Drain both pipes while waiting: verbose GTK logging can fill a pipe.
    let stdout = capture(child.stdout.take().unwrap());
    let stderr = capture(child.stderr.take().unwrap());
    // A broken main loop must not hang the entire suite indefinitely.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let timed_out = loop {
        if child.try_wait().unwrap().is_some() {
            break false;
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            break true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let status = child.wait().unwrap();
    let stdout = stdout.join().unwrap().unwrap();
    let stderr = stderr.join().unwrap().unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(
        !timed_out && status.success(),
        "{name}: timed out: {timed_out}\n{}\n{}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
}

fn capture(
    mut pipe: impl std::io::Read + Send + 'static,
) -> std::thread::JoinHandle<std::io::Result<Vec<u8>>> {
    std::thread::spawn(move || {
        use std::io::Read;
        let mut bytes = Vec::new();
        pipe.by_ref().take(1024 * 1024).read_to_end(&mut bytes)?;
        // Keep draining after the diagnostic limit without retaining more data.
        std::io::copy(&mut pipe, &mut std::io::sink())?;
        Ok(bytes)
    })
}

fn application() -> (gtk::Application, Rc<Shared>) {
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .application_id(format!("dev.soi.Test.Run{}", Uuid::new_v4().simple()))
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    app.set_default();
    let shared = init_shared(&app);
    {
        let mut settings = shared.settings.borrow_mut();
        settings.shell = Some("/bin/sh".into());
        // Not on the desktop of whoever runs the tests.
        settings.desktop_notifications = Some(false);
    }
    (app, shared)
}

fn wait_until(mut check: impl FnMut() -> bool) {
    wait_until_for(std::time::Duration::from_secs(5), &mut check);
}

fn wait_until_for(timeout: std::time::Duration, mut check: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + timeout;
    let context = glib::MainContext::default();
    while !check() {
        assert!(
            std::time::Instant::now() < deadline,
            "live context did not synchronize"
        );
        for _ in 0..100 {
            if !context.pending() {
                break;
            }
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn saved_window(id: Uuid) -> WindowSession {
    Session::load()
        .into_windows()
        .into_iter()
        .find(|w| w.id == id)
        .unwrap()
}

fn reopen(from: &App, id: Uuid) {
    from.window
        .lookup_action("open-window")
        .unwrap()
        .activate(Some(&id.to_string().to_variant()));
}

fn mapped_label(widget: &gtk::Widget, text: &str) -> Option<gtk::Label> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>()
        && label.text() == text
        && label.is_mapped()
    {
        return Some(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(label) = mapped_label(&widget, text) {
            return Some(label);
        }
        child = widget.next_sibling();
    }
    None
}

fn double_click(widget: &impl IsA<gtk::Widget>) {
    let widget = widget
        .ancestor(gtk::ListBoxRow::static_type())
        .unwrap_or_else(|| widget.clone().upcast());
    wait_until(|| widget.is_mapped() && widget.width() > 0 && widget.height() > 0);
    let controllers = widget.observe_controllers();
    let gesture = (0..controllers.n_items())
        .filter_map(|i| controllers.item(i))
        .find_map(|controller| {
            controller
                .downcast::<gtk::GestureClick>()
                .ok()
                .filter(|click| {
                    click.propagation_phase() == gtk::PropagationPhase::Capture
                        && click.button() == gdk::BUTTON_PRIMARY
                })
        })
        .expect("double-click rename gesture");
    gesture.emit_by_name::<()>("pressed", &[&2i32, &0.0f64, &0.0f64]);
}

/// The ids of the window switcher's rows, open windows first.
fn switcher_rows(state: &App) -> Vec<String> {
    fn collect(widget: &gtk::Widget, rows: &mut Vec<String>) {
        if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
            rows.push(row.widget_name().to_string());
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            collect(&widget, rows);
            child = widget.next_sibling();
        }
    }
    let mut rows = Vec::new();
    collect(state.window_list.upcast_ref(), &mut rows);
    rows
}

fn switcher_lists_open_and_closed_windows_aligned() {
    isolated("switcher_lists_open_and_closed_windows_aligned", || {
        let (_app, shared) = application();
        let first = new_window(&shared, None, true);
        let second = new_window(&shared, None, true);
        let (first_id, second_id) = (first.id.get().to_string(), second.id.get().to_string());
        assert_eq!(switcher_rows(&first), [first_id.clone(), second_id.clone()]);
        second.name.replace("Closed one".into());
        second.window.close();
        assert_eq!(
            switcher_rows(&first),
            [first_id, second_id],
            "a closed window stays in the list"
        );
        first.window.present();
        wait_until(|| first.window_button.is_mapped());
        first.window_button.popup();
        let popover = first.window_button.popover().unwrap();
        let names = [first.name.borrow().clone(), "Closed one".into()];
        wait_until(|| {
            names.iter().all(|name| {
                mapped_label(popover.upcast_ref(), name)
                    .and_then(|label| label.compute_bounds(&popover))
                    .is_some_and(|b| b.width() > 0.0)
            })
        });
        let positions: Vec<f32> = names
            .iter()
            .map(|name| {
                mapped_label(popover.upcast_ref(), name)
                    .unwrap()
                    .compute_bounds(&popover)
                    .unwrap()
                    .x()
            })
            .collect();
        assert!(
            (positions[0] - positions[1]).abs() <= 1.0,
            "open and closed names must align: {positions:?}"
        );
        first.window_button.popdown();
        first.window.close();
    });
}

fn sidebar_names_rename_inline_and_support_commit_cancel_and_empty_input() {
    isolated(
        "sidebar_names_rename_inline_and_support_commit_cancel_and_empty_input",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            let workspace = window.active.get().unwrap();
            let row = find_row(&window, &workspace.to_string()).unwrap();
            double_click(&row);
            let editor = row_name_editor(&row).expect("workspace name must edit inside its row");
            assert!(editor.is_editing());
            editor.set_text("  Development  ");
            editor
                .activate_action("editing.stop", Some(&true.to_variant()))
                .unwrap();
            assert_eq!(
                window.workspaces.borrow()[&workspace]
                    .name
                    .borrow()
                    .as_str(),
                "Development"
            );
            assert_eq!(editor.text(), "Development");
            assert_eq!(find_row(&window, &workspace.to_string()).unwrap(), row);

            rename_workspace(&window, workspace);
            editor.set_text("Discard this");
            editor
                .activate_action("editing.stop", Some(&false.to_variant()))
                .unwrap();
            assert_eq!(editor.text(), "Development");
            assert_eq!(
                window.workspaces.borrow()[&workspace]
                    .name
                    .borrow()
                    .as_str(),
                "Development"
            );
            rename_workspace(&window, workspace);
            editor.set_text("   ");
            editor.stop_editing(true);
            assert_eq!(
                editor.text(),
                "Development",
                "empty names must restore the original name"
            );

            new_group(&window, Vec::new(), None);
            let group = match window.tree.borrow().last().unwrap() {
                Node::Group { id, .. } => *id,
                _ => panic!("group missing"),
            };
            let group_row = find_row(&window, &format!("group:{group}")).unwrap();
            let group_editor =
                row_name_editor(&group_row).expect("group must rename inside its row");
            assert!(group_editor.is_editing());
            group_editor.stop_editing(false);
            double_click(&group_editor);
            assert!(
                group_editor.is_editing(),
                "double-click must start editing group names"
            );
            group_editor.set_text("  Services  ");
            group_editor.stop_editing(true);
            assert_eq!(group_name(&window, group).as_deref(), Some("Services"));
            let saved = saved_window(window.id.get());
            assert!(
                saved
                    .sidebar
                    .iter()
                    .any(|entry| matches!(entry, Entry::Workspace(w) if w.name == "Development"))
            );
            assert!(
                saved
                    .sidebar
                    .iter()
                    .any(|entry| matches!(entry, Entry::Group(g) if g.name == "Services"))
            );
            window.window.close();
        },
    );
}

fn inline_rename_commits_on_focus_loss_and_group_arrows_still_toggle() {
    isolated(
        "inline_rename_commits_on_focus_loss_and_group_arrows_still_toggle",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            wait_until(|| window.window.is_mapped());
            let workspace = window.active.get().unwrap();
            rename_workspace(&window, workspace);
            let row = find_row(&window, &workspace.to_string()).unwrap();
            let editor = row_name_editor(&row).unwrap();
            editor.set_text("Saved on blur");
            let terminal = current_terminal(&window).unwrap();
            terminal.widget().grab_focus();
            wait_until(|| {
                window.workspaces.borrow()[&workspace]
                    .name
                    .borrow()
                    .as_str()
                    == "Saved on blur"
            });
            assert!(
                terminal.widget().is_focus(),
                "committing on blur must not steal focus back"
            );
            new_group(&window, Vec::new(), None);
            finish_inline_renames(&window, false);
            let group = match window.tree.borrow().last().unwrap() {
                Node::Group { id, .. } => *id,
                _ => panic!("group missing"),
            };
            move_to_group(&window, workspace, Some(group));
            let row = find_row(&window, &format!("group:{group}")).unwrap();
            let arrow = row
                .child()
                .unwrap()
                .first_child()
                .unwrap()
                .downcast::<gtk::Button>()
                .unwrap();
            arrow.emit_clicked();
            assert!(
                find_row(&window, &workspace.to_string()).is_none(),
                "arrow must collapse the group"
            );
            let row = find_row(&window, &format!("group:{group}")).unwrap();
            row.child()
                .unwrap()
                .first_child()
                .unwrap()
                .downcast::<gtk::Button>()
                .unwrap()
                .emit_clicked();
            assert!(
                find_row(&window, &workspace.to_string()).is_some(),
                "arrow must expand the group"
            );
            window.window.close();
        },
    );
}

fn new_windows_are_saved_immediately() {
    isolated("new_windows_are_saved_immediately", || {
        let (_app, shared) = application();
        let first = new_window(&shared, None, true);
        let second = new_window(&shared, None, true);
        assert_eq!(
            Session::load().into_windows().len(),
            2,
            "creating a window must immediately create its saved context"
        );
        second.window.close();
        first.window.close();
    });
}

fn workspace_menu_starts_a_task_in_place() {
    isolated("workspace_menu_starts_a_task_in_place", || {
        let (_app, shared) = application();
        let state = new_window(&shared, None, true);
        let id = state.active.get().unwrap();
        let labels = || {
            let section = sidebar_menu(&state, Some(Item::Workspace(id)))
                .item_link(0, "section")
                .unwrap();
            (0..section.n_items())
                .filter_map(|i| section.item_attribute_value(i, "label", None))
                .filter_map(|v| v.get::<String>())
                .collect::<Vec<_>>()
        };
        assert!(labels().contains(&"New task in this workspace…".to_string()));
        let ws = active_workspace(&state).unwrap();
        ws.task.replace(Some(crate::tasks::TaskContext::new(
            "In place".into(),
            ws.root_dir.clone(),
        )));
        let labels = labels();
        assert!(labels.contains(&"Task details…".to_string()));
        // A task without a branch is no worktree, so there is none to remove.
        assert!(!labels.contains(&"Remove worktree…".to_string()));
        state.close_confirmed.set(true);
        state.window.close();
    });
}

fn image_paste_setting_updates_existing_and_new_terminals() {
    isolated(
        "image_paste_setting_updates_existing_and_new_terminals",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            let first = current_terminal(&state).unwrap();
            assert!(first.image_paste_bridge());
            let page = terminal_page(&state);
            let check = panel::find_descendant(&page, &|w| {
                w.downcast_ref::<gtk::CheckButton>().is_some_and(|c| {
                    c.label().as_deref() == Some("Delegate image paste to terminal apps")
                })
            })
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
            assert!(check.is_active());
            check.set_active(false);
            assert!(!first.image_paste_bridge());
            assert!(!Settings::load_profile(&shared.profile.borrow()).image_paste_bridge());
            check.set_active(true);
            assert!(first.image_paste_bridge());
            assert!(Settings::load_profile(&shared.profile.borrow()).image_paste_bridge());
            new_terminal_workspace(&state, None);
            let second = current_terminal(&state).unwrap();
            assert!(second.image_paste_bridge());
            let disabled = Settings {
                image_paste_bridge: Some(false),
                ..Default::default()
            };
            disabled.save_profile("No bridge").unwrap();
            switch_profile(&state, "No bridge");
            assert!(!first.image_paste_bridge());
            assert!(!second.image_paste_bridge());
            new_terminal_workspace(&state, None);
            let opted_out = current_terminal(&state).unwrap();
            assert!(!opted_out.image_paste_bridge());
            switch_profile(&state, settings::DEFAULT_PROFILE);
            assert!(first.image_paste_bridge());
            assert!(second.image_paste_bridge());
            assert!(opted_out.image_paste_bridge());
            check.set_active(false);
            assert!(!first.image_paste_bridge());
            assert!(!second.image_paste_bridge());
            state.close_confirmed.set(true);
            state.window.close();
        },
    );
}

fn terminal_link_pointer_ownership_and_targets() {
    isolated("terminal_link_pointer_ownership_and_targets", || {
        let (_app, shared) = application();
        let state = new_window(&shared, None, true);
        let terminal = current_terminal(&state).unwrap();
        wait_until(|| terminal.pid().is_some());
        terminal.check_link_gestures_for_test();
        terminal.widget().clipboard().set_text("");
        state.close_confirmed.set(true);
        state.window.close();
    });
}

fn flush_clipboard_reads(clipboard: &gdk::Clipboard) {
    let finished = Rc::new(Cell::new(false));
    let flag = finished.clone();
    clipboard.read_text_async(gio::Cancellable::NONE, move |_| flag.set(true));
    wait_until(|| finished.get());
}

fn image_paste_dispatch_is_local_and_preserves_text() {
    isolated("image_paste_dispatch_is_local_and_preserves_text", || {
        let (_app, shared) = application();
        shared.settings.borrow_mut().image_paste_bridge = Some(true);
        let state = new_window(&shared, None, true);
        let first = current_terminal(&state).unwrap();
        split_pane(
            &state,
            &current_pane(&state).unwrap(),
            gtk::Orientation::Horizontal,
        );
        let terminal = current_terminal(&state).unwrap();
        wait_until(|| terminal.pid().is_some() && first.pid().is_some());
        terminal.widget().grab_focus();
        assert!(terminal.has_terminal_focus());
        let sent = terminal.capture_input_for_test();
        let peer = first.capture_input_for_test();
        toggle_broadcast(&state);
        let clipboard = terminal.widget().clipboard();
        let image =
            gdk::ContentProvider::for_bytes("image/png", &glib::Bytes::from_static(b"not decoded"));
        let text = gdk::ContentProvider::for_value(&"fallback".to_value());
        for provider in [
            image.clone(),
            gdk::ContentProvider::new_union(&[image.clone(), text.clone()]),
        ] {
            clipboard.set_content(Some(&provider)).unwrap();
            run_action(&state, "paste");
            flush_clipboard_reads(&clipboard);
            assert_eq!(&*sent.borrow(), &[0x16], "one key, no accompanying text");
            assert!(
                peer.borrow().is_empty(),
                "image delegation must not broadcast"
            );
            sent.borrow_mut().clear();
        }
        terminal.set_image_paste_bridge(false);
        clipboard.set_content(Some(&image)).unwrap();
        run_action(&state, "paste");
        flush_clipboard_reads(&clipboard);
        assert!(
            sent.borrow().is_empty(),
            "image-only paste remains text-only when explicitly disabled"
        );
        clipboard
            .set_content(Some(&gdk::ContentProvider::new_union(&[
                image.clone(),
                text,
            ])))
            .unwrap();
        run_action(&state, "paste");
        wait_until(|| !sent.borrow().is_empty());
        assert_eq!(&*sent.borrow(), b"fallback");
        sent.borrow_mut().clear();
        peer.borrow_mut().clear();
        toggle_broadcast(&state);
        terminal.set_image_paste_bridge(true);
        for provider in [
            gdk::ContentProvider::for_bytes(
                "application/octet-stream",
                &glib::Bytes::from_static(b"unsupported"),
            ),
            gdk::ContentProvider::for_value(&"".to_value()),
        ] {
            clipboard.set_content(Some(&provider)).unwrap();
            run_action(&state, "paste");
            flush_clipboard_reads(&clipboard);
            assert!(sent.borrow().is_empty());
        }
        terminal.restore("\x1b[?2004h");
        clipboard.set_text("safe\x1b[201~\ntext");
        run_action(&state, "paste");
        wait_until(|| !sent.borrow().is_empty());
        assert_eq!(&*sent.borrow(), b"\x1b[200~safe[201~\rtext\x1b[201~");
        // Direct terminal Ctrl+V is not reinterpreted by the clipboard bridge.
        sent.borrow_mut().clear();
        terminal.type_input(&Input::Key {
            key: gdk::Key::v,
            state: gdk::ModifierType::CONTROL_MASK,
            base: Some('v'),
        });
        assert_eq!(&*sent.borrow(), &[0x16]);
        clipboard.set_text("");
        flush_clipboard_reads(&clipboard);
        state.close_confirmed.set(true);
        state.window.close();
    });
}

/// Activate the real installed callback; this tests focus routing without
/// pretending a synthetic GObject signal verifies native key event mapping.
fn shortcut_for(state: &App, accel: &str) -> Option<gtk::Shortcut> {
    let (key, mods) = parse_accel(accel)?;
    let controller = state.shortcuts.borrow().clone()?;
    (0..controller.n_items())
        .filter_map(|i| controller.item(i))
        .filter_map(|item| item.downcast::<gtk::Shortcut>().ok())
        .find(|shortcut| {
            shortcut
                .trigger()
                .and_downcast::<gtk::KeyvalTrigger>()
                .is_some_and(|trigger| trigger.keyval() == key && trigger.modifiers() == mods)
        })
}

/// Another program copies while soi stays in front, as `pbcopy` in one of
/// its terminals does. Overwrites the clipboard of whoever runs the tests.
fn paste_takes_what_another_program_copied_meanwhile() {
    isolated("paste_takes_what_another_program_copied_meanwhile", || {
        use std::io::Write;
        // Elsewhere GTK hears of changes from the display server.
        if !cfg!(target_os = "macos") {
            return;
        }
        let (_app, shared) = application();
        let state = new_window(&shared, None, true);
        let terminal = current_terminal(&state).unwrap();
        wait_until(|| terminal.pid().is_some());
        terminal.widget().grab_focus();
        assert!(terminal.has_terminal_focus());
        let sent = terminal.capture_input_for_test();
        terminal.widget().clipboard().set_text("old");
        for text in ["new", "newer"] {
            let mut copy = std::process::Command::new("/usr/bin/pbcopy")
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            copy.stdin
                .take()
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
            assert!(copy.wait().unwrap().success());
            run_action(&state, "paste");
            wait_until(|| !sent.borrow().is_empty());
            assert_eq!(&*sent.borrow(), text.as_bytes());
            sent.borrow_mut().clear();
        }
        // What soi copies itself still pastes.
        terminal.widget().clipboard().set_text("own");
        run_action(&state, "paste");
        wait_until(|| !sent.borrow().is_empty());
        assert_eq!(&*sent.borrow(), b"own");
        state.close_confirmed.set(true);
        state.window.close();
    });
}

fn clipboard_shortcuts_respect_editable_focus_and_overrides() {
    isolated(
        "clipboard_shortcuts_respect_editable_focus_and_overrides",
        || {
            let (_app, shared) = application();
            shared.settings.borrow_mut().image_paste_bridge = Some(true);
            let state = new_window(&shared, None, true);
            wait_until(|| state.window.is_mapped());
            let terminal = current_terminal(&state).unwrap();
            let sent = terminal.capture_input_for_test();
            let clipboard = terminal.widget().clipboard();
            let paste_default = keybindings::binding("paste").unwrap().default_accel();
            let activate = |shortcut: &gtk::Shortcut| {
                shortcut.action().unwrap().activate(
                    gtk::ShortcutActionFlags::empty(),
                    &state.window,
                    None,
                )
            };
            let workspace = state.active.get().unwrap();
            rename_workspace(&state, workspace);
            let editor =
                row_name_editor(&find_row(&state, &workspace.to_string()).unwrap()).unwrap();
            wait_until(|| editor.is_editing());
            for id in ["copy", "cut", "paste"] {
                let shortcut =
                    shortcut_for(&state, keybindings::binding(id).unwrap().default_accel())
                        .unwrap();
                assert!(
                    !activate(&shortcut),
                    "{id} must proceed to the rename widget"
                );
            }
            assert!(sent.borrow().is_empty());
            finish_inline_renames(&state, false);

            switcher::open(&state);
            let search =
                panel::find_descendant(state.stack.upcast_ref(), &|w| w.is::<gtk::SearchEntry>())
                    .unwrap();
            search.grab_focus();
            assert!(!activate(&shortcut_for(&state, paste_default).unwrap()));
            search
                .ancestor(gtk::Popover::static_type())
                .unwrap()
                .downcast::<gtk::Popover>()
                .unwrap()
                .popdown();

            open_settings(&state);
            let settings_window = shared.settings_window.upgrade().unwrap();
            wait_until(|| settings_window.is_mapped());
            let settings_stack = shared.settings_stack.upgrade().unwrap();
            settings_stack.set_visible_child_name("terminal");
            let settings_entry =
                panel::find_descendant(&settings_stack.visible_child().unwrap(), &|w| {
                    w.is::<gtk::Entry>()
                })
                .unwrap();
            wait_until(|| settings_entry.is_mapped());
            assert!(settings_entry.grab_focus());
            assert!(
                !shortcut_for(&state, paste_default)
                    .unwrap()
                    .action()
                    .unwrap()
                    .activate(gtk::ShortcutActionFlags::empty(), &settings_window, None)
            );
            settings_window.close();

            // Settings entries and editable text views use the same focused-widget guard.
            let field_window = gtk::Window::new();
            let fields = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let entry = gtk::Entry::new();
            let text = gtk::TextView::new();
            fields.append(&entry);
            fields.append(&text);
            field_window.set_child(Some(&fields));
            field_window.present();
            wait_until(|| field_window.is_mapped());
            for field in [
                entry.upcast_ref::<gtk::Widget>(),
                text.upcast_ref::<gtk::Widget>(),
            ] {
                field.grab_focus();
                for id in ["copy", "cut", "paste"] {
                    let shortcut =
                        shortcut_for(&state, keybindings::binding(id).unwrap().default_accel())
                            .unwrap();
                    assert!(!shortcut.action().unwrap().activate(
                        gtk::ShortcutActionFlags::empty(),
                        &field_window,
                        None
                    ));
                }
            }
            // Direct background action dispatch cannot target the active terminal.
            entry.grab_focus();
            terminal
                .widget()
                .root()
                .unwrap()
                .set_focus(Some(&state.sidebar));
            run_action(&state, "paste");
            assert!(sent.borrow().is_empty());
            field_window.close();

            terminal.widget().grab_focus();
            clipboard.set_text("must be discarded");
            terminal.paste_clipboard();
            rename_workspace(&state, workspace);
            flush_clipboard_reads(&clipboard);
            assert!(
                sent.borrow().is_empty(),
                "pending clipboard read lost its terminal focus"
            );
            finish_inline_renames(&state, false);
            terminal.widget().grab_focus();

            let image = gdk::ContentProvider::for_bytes(
                "image/png",
                &glib::Bytes::from_static(b"unread image"),
            );
            clipboard.set_content(Some(&image)).unwrap();
            shared.keybindings.borrow_mut().set("paste", "<Alt>v");
            reload_shortcuts(&shared);
            assert!(shortcut_for(&state, paste_default).is_none());
            let custom = shortcut_for(&state, "<Alt>v").unwrap();
            assert!(activate(&custom));
            assert_eq!(&*sent.borrow(), &[0x16]);
            assert!(shortcut_hint(&shared, "Paste", "paste").contains(&accel_label("<Alt>v")));
            shared.keybindings.borrow_mut().set("paste", "");
            reload_shortcuts(&shared);
            assert!(shortcut_for(&state, "<Alt>v").is_none());
            assert!(shortcut_for(&state, paste_default).is_none());
            shared.keybindings.borrow_mut().reset_all();
            reload_shortcuts(&shared);
            assert!(shortcut_for(&state, paste_default).is_some());
            assert!(shared.settings.borrow().image_paste_bridge());
            clipboard.set_text("");
            flush_clipboard_reads(&clipboard);
            state.close_confirmed.set(true);
            state.window.close();
        },
    );
}

fn tasks_menu_items_show_their_shortcuts() {
    isolated("tasks_menu_items_show_their_shortcuts", || {
        let (_app, shared) = application();
        let state = new_window(&shared, None, true);
        let accel = |label: &str| {
            let menu = &state.task_menu;
            (0..menu.n_items())
                .find(|&i| {
                    menu.item_attribute_value(i, "label", None)
                        .and_then(|v| v.get::<String>())
                        .as_deref()
                        == Some(label)
                })
                .and_then(|i| menu.item_attribute_value(i, "accel", None))
                .and_then(|v| v.get::<String>())
        };
        let default = |id| crate::keybindings::binding(id).unwrap().default_accel();
        assert_eq!(
            accel("New task worktree…").as_deref(),
            Some(default("task-new"))
        );
        assert_eq!(
            accel("Inspect changes…").as_deref(),
            Some(default("task-changes"))
        );
        // A changed shortcut shows at once; one turned off shows nothing.
        shared
            .keybindings
            .borrow_mut()
            .set("task-history", "<Alt>h");
        shared.keybindings.borrow_mut().set("task-archive", "");
        reload_shortcuts(&shared);
        assert_eq!(accel("Session history…").as_deref(), Some("<Alt>h"));
        assert_eq!(accel("Archived workspaces…"), None);
        state.window.close();
    });
}

fn closing_a_window_retains_its_context() {
    isolated("closing_a_window_retains_its_context", || {
        let (_app, shared) = application();
        let first = new_window(&shared, None, true);
        let second = new_window(&shared, None, true);
        second.name.replace("Retained window".into());
        save_all(&shared);
        second.window.close();
        let saved = Session::load().into_windows();
        assert!(
            saved
                .iter()
                .any(|w| w.name.as_deref() == Some("Retained window")),
            "closing an extra window must retain its saved context"
        );
        let context = saved_window(second.id.get());
        assert!(context.closed);
        assert!(
            second.panes.borrow().is_empty(),
            "closed contexts must release live terminals"
        );
        assert!(
            switcher_rows(&first).contains(&second.id.get().to_string()),
            "switcher must list the saved context"
        );
        reopen(&first, second.id.get());
        let reopened = shared
            .windows()
            .into_iter()
            .find(|w| w.id.get() == second.id.get())
            .unwrap();
        assert_eq!(snapshot(&reopened).sidebar, context.sidebar);
        assert!(!saved_window(second.id.get()).closed);
        reopen(&first, second.id.get());
        assert_eq!(
            shared.windows().len(),
            2,
            "reopening an open context must only focus it"
        );
        assert_eq!(Session::load().into_windows().len(), 2);
        reopened.window.close();
        first.window.close();
    });
}

fn saved_windows_open_in_place() {
    isolated("saved_windows_open_in_place", || {
        let (_app, shared) = application();
        let first = new_window(&shared, None, true);
        let second = new_window(&shared, None, true);
        second.name.replace("Work".into());
        new_terminal_workspace(&second, None);
        save_all(&shared);
        let (first_id, second_id) = (first.id.get(), second.id.get());
        let work = snapshot(&second).sidebar;
        second.window.close();
        first
            .window
            .lookup_action("swap-window")
            .unwrap()
            .activate(Some(&second_id.to_string().to_variant()));
        assert_eq!(shared.windows().len(), 1, "no new window");
        assert_eq!(first.id.get(), second_id);
        assert_eq!(*first.name.borrow(), "Work");
        assert_eq!(snapshot(&first).sidebar, work);
        assert!(saved_window(first_id).closed, "the old one is saved");
        assert!(!saved_window(second_id).closed);
        let state = first.window.action_state("open-window").unwrap();
        assert_eq!(state.get::<String>().unwrap(), second_id.to_string());
        // And back again.
        first
            .window
            .lookup_action("swap-window")
            .unwrap()
            .activate(Some(&first_id.to_string().to_variant()));
        assert_eq!(first.id.get(), first_id);
        assert!(saved_window(second_id).closed);
        first.window.close();
    });
}

fn starting_again_brings_back_a_saved_window() {
    isolated("starting_again_brings_back_a_saved_window", || {
        let (_app, shared) = application();
        let first = new_window(&shared, None, true);
        let second = new_window(&shared, None, true);
        let second_id = second.id.get();
        second.window.close();
        reopen_last(&shared);
        assert_eq!(shared.windows().len(), 2);
        assert!(window_with(&shared, second_id).is_some());
        reopen_last(&shared);
        assert_eq!(shared.windows().len(), 2, "nothing saved: no new window");
        for window in shared.windows().into_iter().rev() {
            window.window.close();
        }
        drop(first);
    });
}

fn saved_windows_can_be_deleted() {
    isolated("saved_windows_can_be_deleted", || {
        let (_app, shared) = application();
        let first = new_window(&shared, None, true);
        let second = new_window(&shared, None, true);
        let third = new_window(&shared, None, true);
        let tab = second.panes.borrow().values().next().unwrap().tabs.borrow()[0].id;
        session::scrollback::save(tab, "output").unwrap();
        second.window.close();
        third.window.close();
        let delete = |target: &str| {
            first
                .window
                .lookup_action("delete-window")
                .unwrap()
                .activate(Some(&target.to_variant()));
        };
        delete(&second.id.get().to_string());
        let saved: Vec<Uuid> = Session::load()
            .into_windows()
            .iter()
            .map(|w| w.id)
            .collect();
        assert_eq!(saved, [first.id.get(), third.id.get()]);
        // Cleanup now waits for the deletion's layout write acknowledgment.
        wait_until(|| session::scrollback::load(tab).unwrap().is_none());
        delete("all");
        assert_eq!(Session::load().into_windows().len(), 1);
        assert_eq!(
            switcher_rows(&first),
            [first.id.get().to_string()],
            "no closed windows left"
        );
        first.window.close();
    });
}

fn context_live_updates_groups_splits_tabs_and_directories() {
    isolated(
        "context_live_updates_groups_splits_tabs_and_directories",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            let project = home_dir().join("project");
            fs::create_dir(&project).unwrap();
            let pane = current_pane(&window).unwrap();
            new_tab(&window, &pane, Some(project));
            let selected = current_pane(&window).unwrap();
            split_pane(&window, &selected, gtk::Orientation::Horizontal);
            let workspace = window.active.get().unwrap();
            let at = detach(&mut window.tree.borrow_mut(), workspace);
            new_group(&window, vec![workspace], at);
            // Exercise the regular autosave source: no explicit save here.
            wait_until(|| saved_window(window.id.get()) == snapshot(&window));
            let saved = saved_window(window.id.get());
            let Entry::Group(group) = &saved.sidebar[0] else {
                panic!("group not saved")
            };
            assert_eq!(group.workspaces[0].tabs.len(), 2);
            let Layout::Split { start, end, .. } = &group.workspaces[0].tabs[1].layout else {
                panic!("split not saved")
            };
            let Layout::Pane { cwd, .. } = &**start else {
                panic!("pane not saved")
            };
            assert_eq!(*cwd, home_dir().join("project"));
            assert!(matches!(**end, Layout::Pane { .. }));
            window.window.close();
        },
    );
}

fn restart_restores_open_windows_and_retains_closed_contexts() {
    isolated(
        "restart_restores_open_windows_and_retains_closed_contexts",
        || {
            let (app, shared) = application();
            let first = new_window(&shared, None, true);
            let second = new_window(&shared, None, true);
            let first_id = first.id.get();
            let second_id = second.id.get();
            second.window.close();
            first.window.close();

            wait_until(|| first.closing.get());
            let restored = init_shared(&app);
            restore_windows(&restored);
            let windows = restored.windows();
            assert_eq!(
                windows.len(),
                1,
                "closed contexts must not reopen automatically"
            );
            assert_eq!(windows[0].id.get(), first_id);
            assert!(
                restored
                    .session
                    .borrow()
                    .windows
                    .iter()
                    .any(|w| w.id == second_id && w.closed)
            );
            assert_eq!(
                next_window_name(&restored),
                "Window 3",
                "closed names stay reserved"
            );
            reopen(&windows[0], second_id);
            let reopened = restored
                .windows()
                .into_iter()
                .find(|w| w.id.get() == second_id)
                .unwrap();
            assert_eq!(restored.session.borrow().windows.len(), 2);
            reopened.window.close();
            windows[0].window.close();
        },
    );
}

fn numbers_count_within_the_group_and_groups_switch() {
    isolated("numbers_count_within_the_group_and_groups_switch", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let a = window.active.get().unwrap();
        new_terminal_workspace(&window, None);
        let b = window.active.get().unwrap();
        new_terminal_workspace(&window, None);
        let c = window.active.get().unwrap();
        new_terminal_workspace(&window, None);
        let d = window.active.get().unwrap();
        // Sidebar: a, group [b, c], d.
        new_group(&window, Vec::new(), None);
        let group = match window.tree.borrow().last().unwrap() {
            Node::Group { id, .. } => *id,
            Node::Workspace(_) => panic!("group missing"),
        };
        move_to_group(&window, b, Some(group));
        move_to_group(&window, c, Some(group));
        let go = |action: &str| {
            run_action(&window, action);
            window.active.get().unwrap()
        };

        select_workspace(&window, c);
        assert_eq!(go("workspace-1"), b, "first of the group");
        assert_eq!(go("workspace-2"), c);
        assert_eq!(go("workspace-3"), c, "no third in the group");
        assert_eq!(go("next-workspace"), b, "wrap inside this group");
        assert_eq!(
            go("previous-workspace"),
            c,
            "wrap backward inside this group"
        );
        select_workspace(&window, a);
        assert_eq!(go("workspace-2"), d, "second ungrouped");
        assert_eq!(
            go("next-workspace"),
            a,
            "ungrouped workspaces cycle together"
        );
        assert_eq!(go("previous-workspace"), d);

        // Groups come back to where you were in them.
        assert_eq!(go("next-group"), c);
        assert_eq!(go("next-group"), d, "around to the ungrouped");
        assert_eq!(go("previous-group"), c);
        assert_eq!(go("workspace-1"), b);
        assert_eq!(go("previous-group"), d);
        assert_eq!(go("next-group"), b);
        window.window.close();
    });
}

fn the_agents_panel_keeps_its_width() {
    isolated("the_agents_panel_keeps_its_width", || {
        let (app, shared) = application();
        let window = new_window(&shared, None, true);
        panel::show(&window, true);
        let content = window
            .agents
            .panel
            .parent()
            .and_downcast::<gtk::Paned>()
            .unwrap();
        wait_until(|| content.width() > 0);
        content.set_position(content.width() - 500);
        wait_until(|| panel::width(&window) == 500);
        save_all(&shared);
        let id = window.id.get();
        assert_eq!(saved_window(id).agents_width, 500);
        window.window.close();

        wait_until(|| window.closing.get());
        let restored = init_shared(&app);
        restore_windows(&restored);
        let window = &restored.windows()[0];
        wait_until(|| window.agents.panel.width() > 0);
        // Also once the window has settled.
        let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
        wait_until(|| std::time::Instant::now() > until);
        assert_eq!(panel::width(window), 500);
        save_all(&restored);
        assert_eq!(saved_window(id).agents_width, 500);
        window.window.close();
    });
}

fn the_sidebar_hides_and_stays_hidden_after_a_restart() {
    isolated("the_sidebar_hides_and_stays_hidden_after_a_restart", || {
        let (app, shared) = application();
        let window = new_window(&shared, None, true);
        let main = window.window.child().and_downcast::<gtk::Paned>().unwrap();
        wait_until(|| main.width() > 0);
        main.set_position(300);
        wait_until(|| main.position() == 300);
        // Focus in the sidebar moves to the terminal when it hides.
        window.list.grab_focus();
        run_action(&window, "toggle-sidebar");
        assert!(!actions::sidebar_shown(&window));
        assert!(
            gtk::prelude::GtkWindowExt::focus(&window.window)
                .is_none_or(|focus| !focus.is_ancestor(&main.start_child().unwrap()))
        );
        save_all(&shared);
        let id = window.id.get();
        assert!(saved_window(id).sidebar_hidden);
        assert_eq!(saved_window(id).sidebar_width, 300);
        window.window.close();

        wait_until(|| window.closing.get());
        let restored = init_shared(&app);
        restore_windows(&restored);
        let window = &restored.windows()[0];
        assert!(!actions::sidebar_shown(window));
        run_action(window, "toggle-sidebar");
        assert!(actions::sidebar_shown(window));
        let main = window.window.child().and_downcast::<gtk::Paned>().unwrap();
        wait_until(|| main.width() > 0);
        assert_eq!(main.position(), 300);
        save_all(&restored);
        assert!(!saved_window(id).sidebar_hidden);
        window.window.close();
    });
}

fn windows_maximize_and_zoom_is_kept() {
    isolated("windows_maximize_and_zoom_is_kept", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        wait_until(|| window.window.is_mapped());
        run_action(&window, "maximize-window");
        wait_until(|| window.window.is_maximized());
        run_action(&window, "maximize-window");
        wait_until(|| !window.window.is_maximized());

        if cfg!(target_os = "macos") {
            let surface = window.window.surface().unwrap();
            let screen = gdk::prelude::DisplayExt::monitor_at_surface(&surface.display(), &surface)
                .unwrap()
                .geometry();
            // Each move sticks, also after another one.
            for (action, wide) in [
                ("snap-top", false),
                ("snap-left", true),
                ("snap-bottom", false),
                ("snap-right", true),
            ] {
                let snapped = || {
                    let (w, h) = (window.window.width(), window.window.height());
                    if wide {
                        (w - screen.width() / 2).abs() <= 2 && h > screen.height() / 2
                    } else {
                        (w - screen.width()).abs() <= 2 && h < screen.height() * 2 / 3
                    }
                };
                run_action(&window, action);
                wait_until(snapped);
                // GTK used to put the old size back a moment later.
                let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
                wait_until(|| std::time::Instant::now() > until);
                assert!(snapped(), "{action} didn't stay");
            }
        }

        run_action(&window, "zoom-in");
        persist::save_all(&shared);
        let zoom = Session::load().zoom.expect("zoom saved");
        assert!((zoom - 1.1).abs() < 1e-9, "{zoom}");
        // Starting again: zoomed from the first terminal on.
        let (_again, restarted) = application();
        assert!((restarted.zoom.get() - 1.1).abs() < 1e-9);
        let font = |shared: &Shared| shared.theme.borrow().font.as_ref().map(|f| f.size());
        assert_eq!(font(&restarted), font(&shared), "the zoomed font");
        run_action(&window, "zoom-reset");
        persist::save_all(&shared);
        assert_eq!(Session::load().zoom, None, "normal size isn't saved");
        window.window.close();
    });
}

fn main_tabs_keep_independent_splits_and_focus() {
    isolated("main_tabs_keep_independent_splits_and_focus", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let first = current_pane(&window).unwrap();
        split_pane(&window, &first, gtk::Orientation::Horizontal);
        let focused = current_pane(&window).unwrap();
        run_action(&window, "new-tab");
        let second_tab_pane = current_pane(&window).unwrap();
        let ws = active_workspace(&window).unwrap();
        assert_eq!(ws.tabs.borrow().len(), 2);
        assert_eq!(tab_panes(&ws.current_tab()).len(), 1);
        run_action(&window, "tab-1");
        assert_eq!(current_pane(&window), Some(focused));
        assert_eq!(tab_panes(&ws.current_tab()).len(), 2);
        run_action(&window, "tab-2");
        assert_eq!(current_pane(&window), Some(second_tab_pane));
        run_action(&window, "next-tab");
        assert_eq!(ws.active_tab.get(), 0);
        run_action(&window, "previous-tab");
        assert_eq!(ws.active_tab.get(), 1);
        let saved = workspace_snapshot(&window, window.active.get().unwrap()).unwrap();
        assert_eq!(saved.tabs.len(), 2);
        assert_eq!(saved.active_tab, 1);
        assert!(matches!(saved.tabs[0].layout, Layout::Split { .. }));
        assert!(matches!(saved.tabs[1].layout, Layout::Pane { .. }));
        window.window.close();
    });
}

fn main_tab_drag_reorders_and_combines_live_layouts() {
    isolated("main_tab_drag_reorders_and_combines_live_layouts", || {
        use layout_drag::{DragItem, DropPlace, Edge, move_layout};
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let ws = active_workspace(&window).unwrap();
        let workspace = window.active.get().unwrap();
        let first = current_pane(&window).unwrap();
        split_pane(&window, &first, gtk::Orientation::Horizontal);
        let first_tab = ws.current_tab().id;
        let original = ws.current_tab().layout.first_child().unwrap();
        let moved_terminal = window.panes.borrow()[&first].current().unwrap();
        new_main_tab(&window, None);
        let second = current_pane(&window).unwrap();
        split_pane(&window, &second, gtk::Orientation::Vertical);
        let second_tab = ws.current_tab().id;
        move_layout(
            &shared,
            DragItem::MainTab(first_tab),
            &window,
            DropPlace::Tabs {
                workspace,
                before: None,
            },
        );
        assert_eq!(
            ws.tabs
                .borrow()
                .iter()
                .map(|tab| tab.id)
                .collect::<Vec<_>>(),
            [second_tab, first_tab]
        );
        assert_eq!(
            ws.current_tab().layout.first_child(),
            Some(original.clone())
        );
        move_layout(
            &shared,
            DragItem::MainTab(first_tab),
            &window,
            DropPlace::Pane {
                pane: second.downgrade(),
                edge: Edge::Right,
            },
        );
        assert_eq!(ws.tabs.borrow().len(), 1);
        assert_eq!(ws.current_tab().id, second_tab);
        assert_eq!(tab_panes(&ws.current_tab()).len(), 4);
        assert!(first.is_ancestor(&ws.current_tab().layout));
        assert!(Rc::ptr_eq(
            &window.panes.borrow()[&first].current().unwrap(),
            &moved_terminal
        ));
        assert_eq!(
            original
                .parent()
                .unwrap()
                .downcast::<gtk::Paned>()
                .unwrap()
                .orientation(),
            gtk::Orientation::Horizontal
        );
        // A whole layout cannot be dropped into one of its own descendants.
        let before = snapshot(&window);
        move_layout(
            &shared,
            DragItem::MainTab(second_tab),
            &window,
            DropPlace::Pane {
                pane: first.downgrade(),
                edge: Edge::Left,
            },
        );
        assert_eq!(snapshot(&window), before);
        let saved = workspace_snapshot(&window, workspace).unwrap();
        assert_eq!(saved.tabs.len(), 1);
        assert!(matches!(saved.tabs[0].layout, Layout::Split { .. }));
        window.window.close();
    });
}

fn pane_drag_moves_between_tabs_and_windows_without_restarting() {
    isolated(
        "pane_drag_moves_between_tabs_and_windows_without_restarting",
        || {
            use layout_drag::{DragItem, DropPlace, Edge, move_layout};
            let (_app, shared) = application();
            let from = new_window(&shared, None, true);
            let first = current_pane(&from).unwrap();
            split_pane(&from, &first, gtk::Orientation::Horizontal);
            let remaining = current_pane(&from).unwrap();
            let terminal = from.panes.borrow()[&first].current().unwrap();
            terminal.terminal.restore("drag-keeps-this-output\r\n");
            let ws = active_workspace(&from).unwrap();
            let original_tab = ws.current_tab().id;
            new_main_tab(&from, None);
            let target = current_pane(&from).unwrap();
            move_layout(
                &shared,
                DragItem::Pane(terminal.id),
                &from,
                DropPlace::Pane {
                    pane: target.downgrade(),
                    edge: Edge::Left,
                },
            );
            assert_eq!(tab_panes(&ws.tabs.borrow()[0]), [remaining]);
            assert_eq!(tab_panes(&ws.current_tab()).len(), 2);
            let workspace = from.active.get().unwrap();
            move_layout(
                &shared,
                DragItem::Pane(terminal.id),
                &from,
                DropPlace::Tabs {
                    workspace,
                    before: Some(original_tab),
                },
            );
            assert_eq!(ws.tabs.borrow().len(), 3);
            assert_eq!(ws.active_tab.get(), 0);
            assert_eq!(
                tab_panes(&ws.current_tab()).as_slice(),
                std::slice::from_ref(&first)
            );
            let moved_tab = ws.current_tab().id;
            new_terminal_workspace(&from, None);
            let other_workspace = from.active.get().unwrap();
            move_layout(
                &shared,
                DragItem::MainTab(moved_tab),
                &from,
                DropPlace::Tabs {
                    workspace: other_workspace,
                    before: None,
                },
            );
            assert_eq!(ws.tabs.borrow().len(), 2);
            assert_eq!(active_workspace(&from).unwrap().current_tab().id, moved_tab);
            assert_eq!(current_pane(&from), Some(first.clone()));
            let to = new_window(&shared, None, true);
            let destination = to.active.get().unwrap();
            let before = active_workspace(&to).unwrap().current_tab().id;
            move_layout(
                &shared,
                DragItem::MainTab(moved_tab),
                &to,
                DropPlace::Tabs {
                    workspace: destination,
                    before: Some(before),
                },
            );
            assert!(!from.panes.borrow().contains_key(&first));
            assert!(Rc::ptr_eq(
                &to.panes.borrow()[&first].current().unwrap(),
                &terminal
            ));
            assert_eq!(current_pane(&to), Some(first.clone()));
            assert!(
                terminal
                    .terminal
                    .export(20)
                    .contains("drag-keeps-this-output")
            );
            // Main-tab buttons must act on their new workspace/window after moving.
            run_action(&to, "next-tab");
            let button = active_workspace(&to).unwrap().tabs.borrow()[0]
                .button
                .clone();
            let gestures = button.observe_controllers();
            let click = (0..gestures.n_items())
                .filter_map(|i| gestures.item(i))
                .find_map(|controller| controller.downcast::<gtk::GestureClick>().ok())
                .unwrap();
            click.emit_by_name::<()>("released", &[&1i32, &0.0f64, &0.0f64]);
            assert_eq!(current_pane(&to), Some(first.clone()));
            // A pane dragged out of a workspace's only tab leaves a usable fresh shell.
            let third = new_window(&shared, None, true);
            let sole = current_pane(&third).unwrap();
            let sole_terminal = third.panes.borrow()[&sole].current().unwrap();
            move_layout(
                &shared,
                DragItem::Pane(sole_terminal.id),
                &to,
                DropPlace::Pane {
                    pane: first.downgrade(),
                    edge: Edge::Bottom,
                },
            );
            assert!(!third.panes.borrow().contains_key(&sole));
            assert!(current_pane(&third).is_some());
            assert!(to.panes.borrow().contains_key(&sole));
            assert_eq!(active_workspace(&third).unwrap().tabs.borrow().len(), 1);
            third.window.close();
            to.window.close();
            from.window.close();
        },
    );
}

fn layout_drop_waits_for_drag_end_and_cancellation_does_nothing() {
    isolated(
        "layout_drop_waits_for_drag_end_and_cancellation_does_nothing",
        || {
            use layout_drag::{DragItem, DropPlace, LayoutDrag, finish_layout_drop};
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            let workspace = window.active.get().unwrap();
            let ws = active_workspace(&window).unwrap();
            let first = ws.current_tab().id;
            new_main_tab(&window, None);
            let second = ws.current_tab().id;
            shared.layout_drag.borrow_mut().pending = Some((
                DragItem::MainTab(first),
                window.id.get(),
                DropPlace::Tabs {
                    workspace,
                    before: None,
                },
            ));
            finish_layout_drop(&shared);
            assert_eq!(ws.tabs.borrow()[0].id, first, "not before drag-end");
            shared.layout_drag.borrow_mut().ended = true;
            finish_layout_drop(&shared);
            wait_until(|| ws.tabs.borrow()[0].id == second);
            assert_eq!(ws.tabs.borrow().len(), 2);
            assert!(shared.layout_drag.borrow().pending.is_none());
            // Cancelling a subsequent drag leaves both layouts alone.
            shared.layout_drag.replace(LayoutDrag::default());
            shared.layout_drag.borrow_mut().ended = true;
            finish_layout_drop(&shared);
            assert_eq!(
                ws.tabs
                    .borrow()
                    .iter()
                    .map(|tab| tab.id)
                    .collect::<Vec<_>>(),
                [second, first]
            );
            // Sources and targets are actually installed, not just movement helpers.
            let button = ws.current_tab().button.clone();
            assert!(
                (0..button.observe_controllers().n_items())
                    .filter_map(|i| button.observe_controllers().item(i))
                    .any(|controller| controller.is::<gtk::DragSource>())
            );
            assert!(
                (0..ws.tab_strip.observe_controllers().n_items())
                    .filter_map(|i| ws.tab_strip.observe_controllers().item(i))
                    .any(|controller| controller.is::<gtk::DropTarget>())
            );
            window.window.close();
        },
    );
}

fn pane_cycling_wraps_within_the_selected_main_tab() {
    isolated("pane_cycling_wraps_within_the_selected_main_tab", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let first = current_pane(&window).unwrap();
        split_pane(&window, &first, gtk::Orientation::Horizontal);
        let second = current_pane(&window).unwrap();
        split_pane(&window, &second, gtk::Orientation::Vertical);
        let third = current_pane(&window).unwrap();
        run_action(&window, "new-tab");
        run_action(&window, "tab-1");
        run_action(&window, "next-pane");
        assert_eq!(current_pane(&window), Some(first));
        run_action(&window, "next-pane");
        assert_eq!(current_pane(&window), Some(second));
        run_action(&window, "next-pane");
        assert_eq!(current_pane(&window), Some(third.clone()));
        run_action(&window, "previous-pane");
        run_action(&window, "previous-pane");
        run_action(&window, "previous-pane");
        assert_eq!(current_pane(&window), Some(third));
        window.window.close();
    });
}

fn quick_switcher_goes_to_the_workspace_typed() {
    isolated("quick_switcher_goes_to_the_workspace_typed", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let renderer = window.active.get().unwrap();
        window.workspaces.borrow()[&renderer]
            .name
            .replace("Renderer".into());
        new_terminal_workspace(&window, None);
        assert_ne!(window.active.get(), Some(renderer));

        switcher::open(&window);
        let find = |test: &dyn Fn(&gtk::Widget) -> bool| {
            panel::find_descendant(window.stack.upcast_ref(), test).unwrap()
        };
        let entry = find(&|w| w.is::<gtk::SearchEntry>())
            .downcast::<gtk::SearchEntry>()
            .unwrap();
        let list = find(&|w| w.is::<gtk::ListBox>())
            .downcast::<gtk::ListBox>()
            .unwrap();
        let rows = || (0..).map_while(|i| list.row_at_index(i)).count();
        assert_eq!(rows(), 2, "every workspace to start with");
        entry.set_text("rend");
        wait_until(|| rows() == 1);
        entry.emit_activate();
        assert_eq!(window.active.get(), Some(renderer));
        window.window.close();
    });
}

fn terminal_output_comes_back_after_a_restart() {
    isolated("terminal_output_comes_back_after_a_restart", || {
        use std::os::unix::fs::PermissionsExt;
        let shell = |name: &str, text: &str| {
            let path = home_dir().join(name);
            fs::write(
                &path,
                format!("#!/bin/sh\nprintf '{text}\\r\\n'\nexec sleep 60\n"),
            )
            .unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            path.to_string_lossy().into_owned()
        };
        let (app, shared) = application();
        shared.settings.borrow_mut().shell = Some(shell("before", "from before the restart"));
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let kept = window.panes.borrow()[&pane].current().unwrap();
        wait_until(|| kept.terminal.export(10).contains("from before"));
        // A tab closed before quitting doesn't come back by itself; its
        // output is kept to reopen it.
        new_tab(&window, &pane, None);
        let closed_pane = current_pane(&window).unwrap();
        let closed = window.panes.borrow()[&closed_pane].current().unwrap();
        wait_until(|| closed.terminal.export(10).contains("from before"));
        save_output(&shared, &shared.windows());
        assert!(session::scrollback::load(closed.id).unwrap().is_some());
        close_tab(&window, &closed_pane, &closed);
        window.window.close();
        wait_until(|| window.closing.get());
        assert!(session::scrollback::load(kept.id).unwrap().is_some());
        assert!(session::scrollback::load(closed.id).unwrap().is_some());

        let restored = init_shared(&app);
        restored.settings.borrow_mut().shell = Some(shell("after", "after the restart"));
        restore_windows(&restored);
        let window = &restored.windows()[0];
        let pane = current_pane(window).unwrap();
        let tab = window.panes.borrow()[&pane].tabs.borrow()[0].clone();
        assert_eq!(tab.id, kept.id, "tabs keep their identity");
        wait_until(|| tab.terminal.export(10).contains("after the restart"));
        let text = tab.terminal.export(10);
        let before = text
            .find("from before the restart")
            .expect("old output is back");
        assert!(before < text.find("restored").unwrap());
        assert!(text.find("restored").unwrap() < text.find("after the restart").unwrap());
        window.window.close();
    });
}

fn restarts_without_typing_dont_pile_up_greetings() {
    isolated("restarts_without_typing_dont_pile_up_greetings", || {
        use std::os::unix::fs::PermissionsExt;
        let shell = home_dir().join("greeting-shell");
        fs::write(
            &shell,
            "#!/bin/sh\nprintf 'greeting\\r\\n'\nexec sleep 60\n",
        )
        .unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
        let shell = shell.to_string_lossy().into_owned();
        let (app, shared) = application();
        shared.settings.borrow_mut().shell = Some(shell.clone());
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let id = window.panes.borrow()[&pane].current().unwrap().id;
        // Starts soi again: the tab, once its shell has greeted.
        let restart = |window: &App, shared: &Rc<Shared>| {
            let tab = shared.tabs.borrow()[&id].upgrade().unwrap();
            // The greeting of this start, below what came back.
            wait_until(|| {
                let text = tab.terminal.export(100);
                text[text.rfind("restored").unwrap_or(0)..].contains("greeting")
            });
            save_output(shared, &shared.windows());
            window.close_confirmed.set(true);
            window.window.close();
            wait_until(|| window.closing.get());
            let restored = init_shared(&app);
            restored.settings.borrow_mut().shell = Some(shell.clone());
            restore_windows(&restored);
            let tab = restored.tabs.borrow()[&id].upgrade().unwrap();
            wait_until(|| tab.terminal.export(100).contains("restored"));
            (restored.windows()[0].clone(), restored, tab)
        };
        let (window, shared, _) = restart(&window, &shared);
        let (window, shared, tab) = restart(&window, &shared);
        let text = tab.terminal.export(100);
        assert_eq!(text.matches("restored").count(), 1, "{text}");

        // Used since: saved again, with what it shows now.
        tab.untouched.set(false);
        let (window, _shared, tab) = restart(&window, &shared);
        let text = tab.terminal.export(100);
        assert_eq!(text.matches("restored").count(), 2, "{text}");
        window.close_confirmed.set(true);
        window.window.close();
    });
}

/// Puts a "claude" first on the PATH, also for login shells (macOS), whose
/// system PATH may have a real one (e.g. /opt/homebrew/bin) ahead of it. It
/// says how it was started, then waits `seconds` as a process named claude:
/// on macOS a script's process is named after its interpreter (/bin/sh runs
/// bash). Call before anything reads the environment.
fn fake_claude(seconds: u32) {
    use std::os::unix::fs::PermissionsExt;
    let bin = home_dir().join("bin");
    fs::create_dir(&bin).unwrap();
    let waiting = home_dir().join("agent");
    fs::create_dir(&waiting).unwrap();
    let sleep = ["/bin/sleep", "/usr/bin/sleep"]
        .into_iter()
        .find(|path| Path::new(path).exists())
        .unwrap();
    fs::copy(sleep, waiting.join("claude")).unwrap();
    #[cfg(target_os = "macos")]
    {
        // A copied system binary only runs signed again.
        let signed = std::process::Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(waiting.join("claude"))
            .output()
            .unwrap();
        assert!(signed.status.success());
    }
    let claude = bin.join("claude");
    fs::write(
        &claude,
        format!(
            "#!/bin/sh\necho \"agent $*\"\nexec '{}' {seconds}\n",
            waiting.join("claude").display()
        ),
    )
    .unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        home_dir().join(".profile"),
        format!("PATH=\"{}:$PATH\"\n", bin.display()),
    )
    .unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    // SAFETY: before any thread of this test process reads the environment.
    unsafe { std::env::set_var("PATH", path) };
}

fn agents_resume_in_their_tabs_after_a_restart() {
    isolated("agents_resume_in_their_tabs_after_a_restart", || {
        use std::io::Write;
        // A "claude" that says how it was started, then quits after a while.
        fake_claude(2);
        let (app, shared) = application();
        panel::listen(&shared);
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        let mut socket =
            std::os::unix::net::UnixStream::connect(crate::agents::socket_path().unwrap()).unwrap();
        writeln!(
            socket,
            r#"{{"tab":"{}","state":"done","session":{{"provider":"claude","id":"abc-123"}}}}"#,
            tab.id
        )
        .unwrap();
        drop(socket);
        wait_until(|| tab.resume.borrow().is_some());
        // Elsewhere when soi starts again: it comes back all the same.
        new_terminal_workspace(&window, None);
        let id = tab.id;
        window.window.close();
        wait_until(|| window.closing.get());
        let Entry::Workspace(saved) = &saved_window(window.id.get()).sidebar[0] else {
            panic!("workspace not saved")
        };
        let Layout::Pane { agents, .. } = &saved.tabs[0].layout else {
            panic!("pane not saved")
        };
        assert_eq!(agents[0].as_ref().unwrap().id, "abc-123");

        let restored = init_shared(&app);
        restore_windows(&restored);
        let window = &restored.windows()[0];
        let tab = restored.tabs.borrow()[&id].upgrade().unwrap();
        assert!(!tab.terminal.widget().is_mapped(), "not shown");
        assert!(tab.resume.borrow().is_some(), "kept until the agent quits");
        wait_until(|| tab.terminal.export(10).contains("agent --resume abc-123"));
        wait_until(|| tab.agent.borrow().program.as_deref() == Some("claude"));
        // It quit: a restart now brings back the shell alone.
        wait_until(|| tab.resume.borrow().is_none());
        window.window.close();
    });
}

fn agents_that_never_say_their_session_continue_the_latest() {
    isolated(
        "agents_that_never_say_their_session_continue_the_latest",
        || {
            fake_claude(60);
            let (app, shared) = application();
            let window = new_window(&shared, None, true);
            let pane = current_pane(&window).unwrap();
            let tab = window.panes.borrow()[&pane].current().unwrap();
            tab.terminal.type_ahead("claude\r");
            wait_until(|| tab.agent.borrow().program.as_deref() == Some("claude"));
            assert_eq!(
                *tab.resume.borrow(),
                crate::agents::SessionMetadata::latest("claude")
            );
            window.close_confirmed.set(true);
            window.window.close();

            wait_until(|| window.closing.get());
            let restored = init_shared(&app);
            restore_windows(&restored);
            let window = &restored.windows()[0];
            let pane = current_pane(window).unwrap();
            let tab = window.panes.borrow()[&pane].current().unwrap();
            wait_until(|| tab.terminal.export(10).contains("agent --continue"));
            window.close_confirmed.set(true);
            window.window.close();
        },
    );
}

fn context_tracks_shell_directory_changes() {
    isolated("context_tracks_shell_directory_changes", || {
        use std::os::unix::fs::PermissionsExt;
        let (_app, shared) = application();
        let project = home_dir().join("project");
        fs::create_dir(&project).unwrap();
        let shell = home_dir().join("test-shell");
        fs::write(
            &shell,
            "#!/bin/sh\ncd \"$HOME/project\" || exit\nexec /bin/sh\n",
        )
        .unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
        shared.settings.borrow_mut().shell = Some(shell.to_string_lossy().into_owned());
        let window = new_window(&shared, None, true);
        wait_until(|| {
            let context = saved_window(window.id.get());
            let Entry::Workspace(workspace) = &context.sidebar[0] else {
                return false;
            };
            matches!(&workspace.tabs[workspace.active_tab].layout, Layout::Pane { cwd, .. } if *cwd == project)
        });
        window.window.close();
    });
}

fn agents_report_states_and_alert_until_seen() {
    isolated("agents_report_states_and_alert_until_seen", || {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let (_app, shared) = application();
        // An "agent" in the foreground of each tab: sleep, with job
        // control so it gets the terminal like a program started by hand.
        let shell = home_dir().join("test-shell");
        fs::write(&shell, "#!/bin/sh\nset -m\nsleep 60\nexec /bin/sh\n").unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
        {
            let mut settings = shared.settings.borrow_mut();
            settings.shell = Some(shell.to_string_lossy().into_owned());
            settings.agents = Some("sleep".into());
        }
        panel::listen(&shared);
        let window = new_window(&shared, None, true);
        let first = workspace_order(&window)[0];
        let tab = {
            let panes = window.panes.borrow();
            let pane = &workspace_panes(&window, first)[0];
            panes[pane].tabs.borrow()[0].clone()
        };
        // Terminals start once they have a size.
        wait_until(|| tab.terminal.pid().is_some());
        // Look elsewhere: a second workspace.
        new_terminal_workspace(&window, None);
        assert_ne!(window.active.get(), Some(first));
        wait_until(|| tab.agent.borrow().program.as_deref() == Some("sleep"));
        assert!(
            !tab.agent.borrow().unseen,
            "no alert for an agent just found"
        );

        let mut socket =
            std::os::unix::net::UnixStream::connect(crate::agents::socket_path().unwrap()).unwrap();
        writeln!(
            socket,
            r#"{{"tab":"{}","state":"input","message":"Allow edit?"}}"#,
            tab.id
        )
        .unwrap();
        drop(socket);
        wait_until(|| tab.agent.borrow().state == crate::agents::State::Input);
        let agent = tab.agent.borrow().clone();
        assert!(agent.unseen && agent.reported);
        assert_eq!(agent.message, "Allow edit?");

        let ui = &window.agents;
        assert_eq!(ui.count.label(), "1");
        assert!(ui.count.is_visible());
        assert!(tab.dot.get_visible());
        let main = window.workspaces.borrow()[&first].current_tab();
        assert!(main.dot.is_visible(), "the main tab is marked");
        let notice = ui.notices.row_at_index(0).expect("a notification");
        assert_eq!(notice.widget_name(), tab.id.to_string().as_str());
        assert!(
            panel::find_descendant(notice.upcast_ref(), &|w| w
                .downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.label().contains("Allow edit?")))
            .is_some()
        );
        let row = find_row(&window, &first.to_string()).unwrap();
        let dot =
            panel::find_descendant(row.upcast_ref(), &|w| w.has_css_class("agent-dot")).unwrap();
        assert!(dot.is_visible(), "the workspace is marked");
        let agent_row = (0..)
            .map_while(|i| ui.list.row_at_index(i))
            .find(|row| row.widget_name() == tab.id.to_string().as_str())
            .expect("a row in the agents panel");
        assert!(agent_row.has_css_class("unseen"));
        // It asks: a reply box, which types into the tab.
        let reply =
            panel::find_descendant(agent_row.upcast_ref(), &|w| w.has_css_class("agent-reply"))
                .unwrap()
                .downcast::<gtk::Entry>()
                .unwrap();
        assert!(reply.get_visible(), "(the panel itself is hidden)");
        reply.set_text("yes-from-panel");
        reply.emit_activate();
        assert_eq!(reply.text(), "");
        wait_until(|| tab.terminal.export(20).contains("yes-from-panel"));
        // Typing a reply survives rows coming and going around it.
        panel::show(&window, true);
        wait_until(|| reply.is_mapped());
        let second = window.active.get().unwrap();
        wait_until(|| (0..).map_while(|i| ui.list.row_at_index(i)).count() == 2);
        // The other agent's row goes away (closing its workspace would
        // move the focus to a terminal on its own).
        let other = {
            let panes = window.panes.borrow();
            let pane = &workspace_panes(&window, second)[0];
            panes[pane].tabs.borrow()[0].clone()
        };
        select_workspace(&window, first);
        reply.grab_focus();
        reply.set_text("half a rep");
        let focus = GtkWindowExt::focus(&window.window).unwrap();
        assert!(focus.is_ancestor(&reply), "typing there");
        other.agent.replace(crate::agents::Agent::default());
        panel::refresh(&shared);
        assert_eq!((0..).map_while(|i| ui.list.row_at_index(i)).count(), 1);
        assert_eq!(reply.text(), "half a rep");
        let focus = GtkWindowExt::focus(&window.window).unwrap();
        assert!(focus.is_ancestor(&reply), "still typing there");
        reply.set_text("");
        panel::show(&window, false);

        // Clicking the row goes there and clears the marks.
        ui.list.emit_by_name::<()>("row-activated", &[&agent_row]);
        assert_eq!(window.active.get(), Some(first));
        assert!(!tab.agent.borrow().unseen);
        assert!(!ui.count.is_visible());
        assert!(!tab.dot.get_visible());

        // Shown or hidden, the panel comes back that way.
        assert!(!saved_window(window.id.get()).agents_panel);
        panel::toggle(&window);
        wait_until(|| saved_window(window.id.get()).agents_panel);
        window.window.close();
    });
}

fn zoomed_panes_fill_the_workspace_until_the_layout_changes() {
    isolated(
        "zoomed_panes_fill_the_workspace_until_the_layout_changes",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            let first = current_pane(&window).unwrap();
            split_pane(&window, &first, gtk::Orientation::Horizontal);
            let ws = active_workspace(&window).unwrap();
            let paned = ws
                .current_tab()
                .layout
                .first_child()
                .unwrap()
                .downcast::<gtk::Paned>()
                .unwrap();
            let second = paned.end_child().unwrap();

            zoom_pane(&window, &first);
            assert!(!second.is_visible(), "the other pane is hidden");
            assert!(first.has_css_class("zoomed"));
            // The layout that's saved is still the split.
            let saved = snapshot(&window);
            let Entry::Workspace(saved) = &saved.sidebar[0] else {
                panic!("workspace not saved")
            };
            assert!(matches!(
                saved.tabs[saved.active_tab].layout,
                Layout::Split { .. }
            ));

            // Saved zoomed, it comes back zoomed.
            let mut copy = workspace_snapshot(&window, window.active.get().unwrap()).unwrap();
            let Layout::Split { start, .. } = &copy.tabs[copy.active_tab].layout else {
                panic!("a split")
            };
            assert!(matches!(**start, Layout::Pane { zoomed: true, .. }));
            copy.id = Uuid::new_v4();
            add_workspace_ui(&window, &copy);
            select_main_tab_id(&window, copy.id, copy.tabs[copy.active_tab].id);
            let restored = window.workspaces.borrow()[&copy.id]
                .current_tab()
                .zoomed
                .upgrade();
            assert!(restored.is_some_and(|pane| pane.has_css_class("zoomed")));

            // Zooming again brings the other one back.
            zoom_pane(&window, &first);
            assert!(second.is_visible());
            assert!(!first.has_css_class("zoomed"));

            // So does splitting a zoomed pane.
            zoom_pane(&window, &first);
            split_pane(&window, &first, gtk::Orientation::Vertical);
            assert!(second.is_visible());
            assert!(ws.current_tab().zoomed.upgrade().is_none());
            window.window.close();
        },
    );
}

fn closed_tabs_reopen_with_their_folder_and_output() {
    isolated("closed_tabs_reopen_with_their_folder_and_output", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let folder = std::env::temp_dir();
        new_tab(&window, &pane, Some(folder.clone()));
        let opened = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&opened].current().unwrap();
        tab.terminal.restore("hello from before\r\n");
        close_tab(&window, &opened, &tab);
        assert_eq!(active_workspace(&window).unwrap().tabs.borrow().len(), 1);

        reopen_tab(&window);
        let reopened = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&reopened].current().unwrap();
        assert_eq!(active_workspace(&window).unwrap().tabs.borrow().len(), 2);
        assert_eq!(tab.cwd, folder);
        wait_until(|| tab.terminal.export(10).contains("hello from before"));
        assert!(shared.session.borrow().closed.is_empty());
        // Nothing left to reopen: nothing happens.
        reopen_tab(&window);
        assert_eq!(active_workspace(&window).unwrap().tabs.borrow().len(), 2);
        window.window.close();
    });
}

fn typing_goes_to_every_pane_while_broadcasting() {
    isolated("typing_goes_to_every_pane_while_broadcasting", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let first = current_pane(&window).unwrap();
        split_pane(&window, &first, gtk::Orientation::Horizontal);
        let panes = workspace_panes(&window, window.active.get().unwrap());
        let tab = |pane: &gtk::Box| window.panes.borrow()[pane].current().unwrap();
        let (from, to) = (tab(&panes[0]), tab(&panes[1]));
        wait_until(|| from.terminal.pid().is_some() && to.terminal.pid().is_some());

        let typed = Input::Text("echo mirrored-$((40+2))\r".into());
        mirror_input(&window, &from, &typed);
        toggle_broadcast(&window);
        assert!(
            active_workspace(&window)
                .unwrap()
                .current_tab()
                .layout
                .has_css_class("broadcast")
        );
        mirror_input(&window, &from, &typed);
        wait_until(|| to.terminal.export(50).matches("mirrored-42").count() == 1);
        assert!(
            !from.terminal.export(50).contains("mirrored"),
            "not twice into the source"
        );
        toggle_broadcast(&window);
        assert!(
            !active_workspace(&window)
                .unwrap()
                .current_tab()
                .broadcast
                .get()
        );
        window.window.close();
    });
}

fn tabs_show_the_progress_programs_report() {
    isolated("tabs_show_the_progress_programs_report", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        wait_until(|| tab.terminal.pid().is_some());
        let bar = panel::find_descendant(tab.button.upcast_ref(), &|w| {
            w.has_css_class("tab-progress")
        })
        .and_downcast::<gtk::ProgressBar>()
        .unwrap();
        let ws = window.active.get().unwrap();
        let row = find_row(&window, &ws.to_string()).unwrap();
        let sidebar = panel::find_descendant(row.upcast_ref(), &|w| w.has_css_class("ws-progress"))
            .and_downcast::<gtk::ProgressBar>()
            .unwrap();
        // Ctrl+U first: the window is on the desktop, keys typed meanwhile
        // can land in it.
        let run = |command: &str| {
            tab.terminal
                .type_input(&Input::Text(format!("\x15{command}\r")))
        };
        run(r"printf '\033]9;4;1;50\007'");
        // Its own flag: the pane's header is hidden while it's alone.
        wait_until(|| bar.get_visible());
        assert_eq!(bar.fraction(), 0.5);
        let main = active_workspace(&window).unwrap().current_tab();
        assert!(main.progress.is_visible(), "on the main tab too");
        assert_eq!(main.progress.fraction(), 0.5);
        assert!(sidebar.is_visible(), "seen from other workspaces too");
        assert_eq!(sidebar.fraction(), 0.5);
        run(r"printf '\033]9;4;2;80\007'");
        wait_until(|| bar.has_css_class("error"));
        run(r"printf '\033]9;4;0\007'");
        wait_until(|| !bar.get_visible());
        assert!(!main.progress.is_visible());
        window.window.close();
    });
}

fn pane_headers_show_only_in_splits() {
    isolated("pane_headers_show_only_in_splits", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let first = current_pane(&window).unwrap();
        let header = |pane: &gtk::Box| pane.first_child().unwrap();
        wait_until(|| !header(&first).is_visible());
        split_pane(&window, &first, gtk::Orientation::Horizontal);
        let second = current_pane(&window).unwrap();
        assert_ne!(first, second);
        wait_until(|| header(&first).is_visible() && header(&second).is_visible());
        close_pane(&window, &second);
        wait_until(|| !header(&first).is_visible());
        window.window.close();
    });
}

fn screen_readers_get_the_lines_and_the_cursor() {
    isolated("screen_readers_get_the_lines_and_the_cursor", || {
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        tab.terminal.restore("$ ls\r\nsrc  docs\r\n$ ec");
        let (text, caret) = tab.terminal.accessible_text();
        assert!(text.starts_with("$ ls\nsrc  docs\n$ ec\n"), "{text:?}");
        assert_eq!(caret, 19, "after \"$ ec\"");
        assert_eq!(
            tab.terminal.widget().accessible_role(),
            gtk::AccessibleRole::Terminal
        );
        window.window.close();
    });
}

fn task_context_preview_and_history_work_in_real_windows() {
    isolated(
        "task_context_preview_and_history_work_in_real_windows",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            let ws = active_workspace(&state).unwrap();
            let plan = home_dir().join("plan.md");
            fs::write(&plan, "# First plan\n\n**safe**").unwrap();
            let mut task =
                crate::tasks::TaskContext::new("Task smoke test".into(), ws.root_dir.clone());
            task.plan = Some(plan.clone());
            task.status = crate::tasks::TaskStatus::Review;
            ws.task.replace(Some(task.clone()));
            save_all(&shared);
            let snapshot = snapshot(&state);
            let saved = snapshot
                .sidebar
                .iter()
                .find_map(|entry| match entry {
                    Entry::Workspace(ws) => ws.task.as_deref(),
                    _ => None,
                })
                .unwrap();
            assert_eq!(saved, &task);
            state
                .window
                .lookup_action("task-preview")
                .unwrap()
                .activate(None);
            let panel = ws.plan_panel.borrow().clone().unwrap();
            wait_until(|| panel.text() == "# First plan\n\n**safe**");
            fs::write(&plan, "# Updated plan").unwrap();
            wait_until(|| panel.text() == "# Updated plan");
            let tab = state
                .panes
                .borrow()
                .values()
                .next()
                .unwrap()
                .current()
                .unwrap();
            tab.agent.borrow_mut().program = Some("claude".into());
            tab.agent.borrow_mut().report(
                crate::agents::State::Done,
                "",
                false,
                std::time::Instant::now(),
            );
            panel::show(&state, true);
            panel::refresh(&shared);
            wait_until(|| {
                mapped_label(
                    state.agents.panel.upcast_ref(),
                    "Task smoke test · Ready for review",
                )
                .is_some()
            });
            tasks::record_report(
                &shared,
                &tab,
                crate::agents::SessionMetadata {
                    provider: "claude".into(),
                    id: "smoke-session".into(),
                },
            );
            wait_until(|| {
                crate::tasks::History::load(&crate::tasks::history_path())
                    .is_ok_and(|h| h.sessions.len() == 1)
            });
            state
                .window
                .lookup_action("task-preview")
                .unwrap()
                .activate(None);
            assert!(ws.plan_split.end_child().is_none());
            state
                .window
                .lookup_action("task-history")
                .unwrap()
                .activate(None);
            state
                .window
                .lookup_action("task-changes")
                .unwrap()
                .activate(None);
            for (action, title) in [
                ("task-new", "New task worktree"),
                ("task-context", "Task details"),
                ("task-history", "Agent session history"),
            ] {
                state.window.lookup_action(action).unwrap().activate(None);
                let windows = gtk::Window::list_toplevels();
                let window = windows
                    .into_iter()
                    .filter_map(|widget| widget.downcast::<gtk::Window>().ok())
                    .find(|window| window.title().as_deref() == Some(title))
                    .expect("task utility window");
                assert!(
                    window.has_css_class("soi-tools"),
                    "{title} must inherit soi's theme"
                );
                wait_until(|| window.is_mapped());
                let expected = shared.theme.borrow().foreground();
                let actual = window.color();
                assert!((actual.red() - expected.red()).abs() < 0.01);
                assert!((actual.green() - expected.green()).abs() < 0.01);
                assert!((actual.blue() - expected.blue()).abs() < 0.01);
                if title == "Task details" {
                    // Saving a change records it in the task's folder,
                    // outside the workspace.
                    let status =
                        panel::find_descendant(window.upcast_ref(), &|w| w.is::<gtk::DropDown>())
                            .and_downcast::<gtk::DropDown>()
                            .unwrap();
                    status.set_selected(3);
                    let save = panel::find_descendant(window.upcast_ref(), &|w| {
                        w.downcast_ref::<gtk::Button>()
                            .is_some_and(|b| b.label().as_deref() == Some("_Save"))
                    })
                    .and_downcast::<gtk::Button>()
                    .unwrap();
                    save.emit_clicked();
                    let task = ws.task.borrow().clone().unwrap();
                    let folder = task.folder.clone().expect("saving gives it a folder");
                    assert!(folder.starts_with(crate::tasks::plans_home()));
                    let metadata = fs::read_to_string(folder.join("metadata.md")).unwrap();
                    assert!(metadata.contains("- Status: Finished\n"), "{metadata}");
                    assert!(
                        metadata.contains(" — Status: Ready for review → Finished\n"),
                        "{metadata}"
                    );
                }
                window.close();
            }
            // Child test exits after checking construction; all state is isolated.
        },
    );
}

fn agent_navigation_keeps_sidebar_geometry_and_terminal_zoom() {
    isolated(
        "agent_navigation_keeps_sidebar_geometry_and_terminal_zoom",
        || {
            use std::os::unix::fs::PermissionsExt;
            let (_app, shared) = application();
            let shell = home_dir().join("agent-shell");
            fs::write(&shell, "#!/bin/sh\nset -m\nsleep 60\nexec /bin/sh\n").unwrap();
            fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
            shared.settings.borrow_mut().shell = Some(shell.to_string_lossy().into_owned());
            shared.settings.borrow_mut().agents = Some("sleep".into());
            let window = new_window(&shared, None, true);
            let first = window.active.get().unwrap();
            wait_until(|| {
                current_terminal(&window).is_some_and(|terminal| terminal.pid().is_some())
            });
            new_terminal_workspace(&window, None);
            panel::show(&window, true);
            wait_until(|| {
                window.agents.list.row_at_index(1).is_some() && window.sidebar.width() > 0
            });
            let row = find_row(&window, &first.to_string()).unwrap();
            let label =
                panel::find_descendant(row.upcast_ref(), &|widget| widget.is::<gtk::Label>())
                    .unwrap()
                    .downcast::<gtk::Label>()
                    .unwrap();
            let geometry = (
                window.sidebar.width(),
                window.sidebar.height(),
                label.layout().pixel_size(),
            );
            let font = label.pango_context().font_description();
            let zoom = shared.zoom.get();
            for index in 0..20 {
                let row = window.agents.list.row_at_index(index % 2).unwrap();
                window
                    .agents
                    .list
                    .emit_by_name::<()>("row-activated", &[&row]);
                std::thread::sleep(std::time::Duration::from_millis(20));
                let context = glib::MainContext::default();
                for _ in 0..100 {
                    if !context.pending() {
                        break;
                    }
                    context.iteration(false);
                }
                assert_eq!(
                    (
                        window.sidebar.width(),
                        window.sidebar.height(),
                        label.layout().pixel_size()
                    ),
                    geometry
                );
                assert_eq!(label.pango_context().font_description(), font);
                assert_eq!(shared.zoom.get(), zoom);
            }
            window.close_confirmed.set(true);
            window.window.close();
        },
    );
}

fn bash_marks_its_commands() {
    isolated("bash_marks_its_commands", || {
        let (_app, shared) = application();
        shared.settings.borrow_mut().shell = Some("bash".into());
        fs::write(
            home_dir().join(".bashrc"),
            "PS1='own$ '\nPROMPT_COMMAND='printf user-prompt'\n",
        )
        .unwrap();
        let window = new_window(&shared, None, true);
        let pane = current_pane(&window).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        wait_until(|| tab.terminal.export(5).contains("own$"));
        tab.terminal.type_input(&Input::Text("false\r".into()));
        wait_until(|| tab.terminal.exit_statuses().contains(&Some(1)));
        assert!(tab.terminal.export(10).contains("user-prompt"));
        window.close_confirmed.set(true);
        window.window.close();
        wait_until(|| window.closing.get());
        crate::term::wait_for_shutdown();
    });
}

fn browse_directory_lists_subfolders_and_cds_on_a_second_press() {
    isolated(
        "browse_directory_lists_subfolders_and_cds_on_a_second_press",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            let ws = active_workspace(&state).unwrap();
            let target = ws.root_dir.join("projects").join("alpha");
            fs::create_dir_all(&target).unwrap();
            let tab = state.panes.borrow()[&current_pane(&state).unwrap()]
                .current()
                .unwrap();
            wait_until(|| tab.terminal.pid().is_some());

            run_action(&state, "browse-directory");
            let browser = state.dir_browser.borrow().clone().unwrap();
            assert_eq!(browser.path_label.label(), tilde(&ws.root_dir));
            let rows = || (0..).map_while(|i| browser.list.row_at_index(i)).count();
            assert!(rows() >= 2, "at least `..` and `projects`");

            // Escape cancels: the entry's own handling must not swallow it
            // before the popover closes.
            browser.entry.emit_stop_search();
            assert!(state.dir_browser.borrow().is_none(), "Escape closes it");
            let pid = tab.terminal.pid().unwrap();
            assert_eq!(
                crate::platform::current().process_cwd(pid),
                Some(ws.root_dir.clone()),
                "cancelling must not cd"
            );
            wait_until(|| tab.terminal.has_terminal_focus());

            run_action(&state, "browse-directory");
            let browser = state.dir_browser.borrow().clone().unwrap();
            browser.entry.set_text("proj");
            wait_until(|| browser.shown.borrow().len() == 1);
            browser.entry.emit_activate();
            assert_eq!(*browser.dir.borrow(), ws.root_dir.join("projects"));

            browser.entry.set_text("alpha");
            wait_until(|| browser.shown.borrow().len() == 1);
            browser.entry.emit_activate();
            assert_eq!(*browser.dir.borrow(), target);

            // The shortcut again `cd`s into the folder shown, not the
            // highlight. A real second press lands on the popover's own key
            // controller, not the window's (the popover is its own GTK
            // root once it has focus) — simulate that controller directly
            // rather than calling `run_action`, which would miss this.
            let controller = (0..browser.entry.observe_controllers().n_items())
                .find_map(|i| {
                    browser
                        .entry
                        .observe_controllers()
                        .item(i)?
                        .downcast::<gtk::EventControllerKey>()
                        .ok()
                })
                .unwrap();
            let handled: bool = controller.emit_by_name(
                "key-pressed",
                &[
                    &glib::translate::IntoGlib::into_glib(gdk::Key::o),
                    &0u32,
                    &gdk::ModifierType::META_MASK,
                ],
            );
            assert!(
                handled,
                "Cmd+O on the popover's own controller must confirm"
            );
            assert!(
                state.dir_browser.borrow().is_none(),
                "closes once confirmed"
            );
            let pid = tab.terminal.pid().unwrap();
            wait_until(|| crate::platform::current().process_cwd(pid).as_deref() == Some(&*target));
            wait_until(|| tab.terminal.has_terminal_focus());

            state.close_confirmed.set(true);
            state.window.close();
        },
    );
}

fn closed_workspaces_reopen_and_closed_things_survive_a_restart() {
    isolated(
        "closed_workspaces_reopen_and_closed_things_survive_a_restart",
        || {
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            new_terminal_workspace(&window, None);
            let ws = window.active.get().unwrap();
            let pane = current_pane(&window).unwrap();
            split_pane(&window, &pane, gtk::Orientation::Horizontal);
            let tab = window.panes.borrow()[&pane].current().unwrap();
            tab.terminal.restore("kept output\r\n");
            window.workspaces.borrow()[&ws]
                .name
                .replace("Project".into());
            close_workspace(&window, ws);
            assert!(!window.workspaces.borrow().contains_key(&ws));

            // Saved with the session: there after a restart.
            save_all(&shared);
            let saved = Session::restored();
            assert!(matches!(
                saved.closed.last(),
                Some(Closed::Workspace(saved)) if saved.id == ws
            ));
            assert!(saved.tab_ids().contains(&tab.id), "its output is kept");

            reopen_tab(&window);
            assert_eq!(window.active.get(), Some(ws));
            assert_eq!(workspace_panes(&window, ws).len(), 2, "both panes");
            assert_eq!(&*window.workspaces.borrow()[&ws].name.borrow(), "Project");
            let pane = workspace_panes(&window, ws)[0].clone();
            let tab = window.panes.borrow()[&pane].current().unwrap();
            wait_until(|| tab.terminal.export(10).contains("kept output"));
            window.close_confirmed.set(true);
            window.window.close();
        },
    );
}

fn the_plan_beside_the_terminal_is_a_live_markdown_editor() {
    isolated(
        "the_plan_beside_the_terminal_is_a_live_markdown_editor",
        || {
            let (_app, shared) = application();
            let state = new_window(&shared, None, true);
            let ws = active_workspace(&state).unwrap();
            let path = home_dir().join(".worktrees/a-long-feature-branch-name/soi/.soi/plan.md");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "# Plan\n\n- [ ] first").unwrap();
            let mut task = crate::tasks::TaskContext::new("Editor".into(), ws.root_dir.clone());
            task.plan = Some(path.clone());
            ws.task.replace(Some(task));
            state
                .window
                .lookup_action("task-preview")
                .unwrap()
                .activate(None);
            let plan = ws.plan_panel.borrow().clone().unwrap();
            wait_until(|| plan.text() == "# Plan\n\n- [ ] first");
            let panel = ws.plan_split.end_child().unwrap();
            // The plan keeps its width while the terminal's title changes
            // (it used to follow, and rewrap with every command).
            wait_until(|| panel.width() > 0);
            let width = panel.width();
            let tab = state.panes.borrow()[&current_pane(&state).unwrap()]
                .current()
                .unwrap();
            wait_until(|| tab.terminal.pid().is_some());
            let titled = |title: &str| {
                tab.terminal
                    .type_input(&Input::Text(format!("\x15printf '\\033]0;{title}\\007'\r")));
                wait_until(|| tab.title.label() == title);
                // A few frames for the layout to follow, if it would.
                let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
                while std::time::Instant::now() < until {
                    glib::MainContext::default().iteration(false);
                }
            };
            titled("a long title that a program sets while it works away");
            assert_eq!(panel.width(), width);
            titled("x");
            assert_eq!(panel.width(), width);
            // Typed text is saved shortly after, and Enter continues the list.
            let buffer = plan.buffer();
            buffer.place_cursor(&buffer.end_iter());
            assert_eq!(
                plan.key(gdk::Key::Return, gdk::ModifierType::empty()),
                glib::Propagation::Stop
            );
            buffer.insert_at_cursor("second");
            wait_until(|| {
                fs::read_to_string(&path).unwrap() == "# Plan\n\n- [ ] first\n- [ ] second"
            });
            // Cmd+arrows go to the line's ends or the plan's, as on a Mac;
            // with Shift they select.
            let meta = gdk::ModifierType::META_MASK;
            let shift = gdk::ModifierType::SHIFT_MASK;
            buffer.place_cursor(&buffer.iter_at_offset(0));
            plan.key(gdk::Key::Right, meta | shift);
            let (from, to) = buffer.selection_bounds().unwrap();
            assert_eq!(buffer.text(&from, &to, false), "# Plan");
            plan.key(gdk::Key::Down, meta);
            assert!(buffer.iter_at_mark(&buffer.get_insert()).is_end());
            plan.key(gdk::Key::Left, meta);
            assert!(buffer.iter_at_mark(&buffer.get_insert()).starts_line());
            plan.key(gdk::Key::Up, meta | shift);
            let (from, to) = buffer.selection_bounds().unwrap();
            assert!(from.is_start() && to.starts_line() && to.offset() > 0);
            buffer.place_cursor(&buffer.end_iter());
            // Enter on an empty item ends the list instead.
            plan.key(gdk::Key::Return, gdk::ModifierType::empty());
            plan.key(gdk::Key::Return, gdk::ModifierType::empty());
            assert!(plan.text().ends_with("- [ ] second\n"), "{:?}", plan.text());
            // Ctrl+B wraps the selection.
            buffer.insert_at_cursor("word");
            let end = buffer.end_iter();
            let mut start = end;
            start.backward_chars(4);
            buffer.select_range(&start, &end);
            plan.key(gdk::Key::b, gdk::ModifierType::CONTROL_MASK);
            wait_until(|| fs::read_to_string(&path).unwrap().ends_with("\n**word**"));
            // A change on disk replaces a clean editor.
            fs::write(&path, "# Changed elsewhere").unwrap();
            wait_until(|| plan.text() == "# Changed elsewhere");
            // A new color scheme recolors the open plan.
            let blue = |theme: &crate::theme::TerminalTheme| theme.ansi_colors()[4];
            let link = || {
                let tag = plan.buffer().tag_table().lookup("link").unwrap();
                tag.property::<gdk::RGBA>("foreground-rgba")
            };
            assert_eq!(link(), blue(&shared.theme.borrow()));
            let scheme = crate::theme::available_schemes()
                .into_iter()
                .filter_map(|choice| crate::theme::named_scheme(&choice.id))
                .find(|scheme| blue(scheme) != blue(&shared.theme.borrow()))
                .unwrap();
            shared.theme.borrow_mut().set_colors_from(scheme);
            apply_colors(&shared);
            assert_eq!(link(), blue(&shared.theme.borrow()));
            // A width dragged to is kept for the next time it opens.
            let split = ws.plan_split.clone();
            split.set_position(split.width() - 500);
            wait_until(|| panel.width() > 450);
            let dragged = split.width() - split.position();
            let toggle = || {
                state
                    .window
                    .lookup_action("task-preview")
                    .unwrap()
                    .activate(None)
            };
            toggle();
            wait_until(|| split.end_child().is_none());
            toggle();
            wait_until(|| split.end_child().is_some());
            assert_eq!(split.width() - split.position(), dragged);
        },
    );
}

fn agents_to_start_can_be_added_edited_and_removed() {
    isolated("agents_to_start_can_be_added_edited_and_removed", || {
        let (_app, _shared) = application();
        let section = presets_section();
        let find = |test: &dyn Fn(&gtk::Widget) -> bool| {
            let mut found = Vec::new();
            let mut stack = vec![section.clone()];
            while let Some(widget) = stack.pop() {
                if test(&widget) {
                    found.push(widget.clone());
                }
                let mut child = widget.last_child();
                while let Some(c) = child {
                    child = c.prev_sibling();
                    stack.push(c);
                }
            }
            found
        };
        let button = |label: &str| {
            find(&|w| {
                w.downcast_ref::<gtk::Button>()
                    .is_some_and(|b| b.label().as_deref() == Some(label))
            })
            .pop()
            .and_downcast::<gtk::Button>()
            .unwrap()
        };
        let saved = || crate::presets::load();
        assert_eq!(
            saved().len(),
            3,
            "Claude Code, OpenCode and Pi to begin with"
        );
        button("Add agent").emit_clicked();
        assert_eq!(saved().len(), 4);
        assert_eq!(saved()[3].name, "New agent");
        // The new card's model: the last "provider/model" entry.
        let model = find(&|w| {
            w.downcast_ref::<gtk::Entry>()
                .and_then(|e| e.placeholder_text())
                .is_some_and(|p| p.contains("provider/model"))
        })
        .into_iter()
        .map(|w| w.downcast::<gtk::Entry>().unwrap())
        .last()
        .unwrap();
        model.set_text("openrouter/qwen/qwen3-coder");
        assert_eq!(saved()[3].model, "openrouter/qwen/qwen3-coder");
        let previews: Vec<String> = find(&|w| w.has_css_class("monospace"))
            .into_iter()
            .map(|w| w.downcast::<gtk::Label>().unwrap().label().to_string())
            .collect();
        assert!(
            previews.contains(
                &"opencode --model openrouter/qwen/qwen3-coder --prompt '<brief>'".to_string()
            ),
            "{previews:?}"
        );
        let removes = find(&|w| {
            w.downcast_ref::<gtk::Button>()
                .is_some_and(|b| b.tooltip_text().as_deref() == Some("Remove this agent"))
        });
        assert_eq!(removes.len(), 4);
        removes
            .last()
            .unwrap()
            .downcast_ref::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        assert_eq!(saved().len(), 3);
    });
}

fn agents_started_directly_show_in_the_agents_panel() {
    isolated("agents_started_directly_show_in_the_agents_panel", || {
        use std::os::unix::fs::PermissionsExt;
        let (_app, shared) = application();
        let window = new_window(&shared, None, true);
        // Like Start with brief: the agent is the tab's only process, not a
        // program started from a shell.
        let agent = home_dir().join("opencode");
        fs::write(&agent, "#!/bin/sh\nsleep 60\n").unwrap();
        fs::set_permissions(&agent, fs::Permissions::from_mode(0o755)).unwrap();
        let pane = current_pane(&window).unwrap();
        // A shell at its prompt still runs nothing.
        let shell = window.panes.borrow()[&pane].current().unwrap();
        wait_until(|| shell.terminal.pid().is_some());
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(shell.terminal.running_program(), None);
        let command = vec![agent.to_string_lossy().into_owned()];
        let pane = new_command_main_tab(&window, &home_dir(), command, &[]).unwrap();
        let tab = window.panes.borrow()[&pane].current().unwrap();
        wait_until(|| tab.terminal.pid().is_some());
        assert_eq!(tab.terminal.running_program().as_deref(), Some("opencode"));
        wait_until(|| {
            panel::refresh(&shared);
            panel::sorted_agents(&shared).iter().any(|(t, agent)| {
                Rc::ptr_eq(t, &tab) && agent.program.as_deref() == Some("opencode")
            })
        });
        window.close_confirmed.set(true);
        window.window.close();
    });
}

fn agents_started_through_a_wrapper_count_as_the_agent() {
    isolated(
        "agents_started_through_a_wrapper_count_as_the_agent",
        || {
            use std::os::unix::fs::PermissionsExt;
            let (_app, shared) = application();
            let window = new_window(&shared, None, true);
            // A wrapper like mate: it gets the tool's command, and runs on.
            let seen = home_dir().join("args");
            let wrapper = home_dir().join("mate");
            fs::write(
                &wrapper,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nsleep 60\n",
                    seen.display()
                ),
            )
            .unwrap();
            fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
            let preset = crate::presets::Preset {
                model: "openai/gpt-6.1-sol".into(),
                wrapper: wrapper.to_string_lossy().into_owned(),
                ..crate::presets::Preset::new("opencode")
            };
            let task = crate::tasks::TaskContext::new("x".into(), home_dir());
            let pane = current_pane(&window).unwrap();
            tasks::launch(
                &window,
                &pane,
                &home_dir(),
                // No opencode on this PATH: the options stay.
                tasks::agent_command(&preset, Some("# Task: x".into()), &task, ""),
            )
            .unwrap();
            wait_until(|| seen.exists() && fs::read_to_string(&seen).unwrap().ends_with('\n'));
            assert_eq!(
                fs::read_to_string(&seen).unwrap(),
                "opencode\n--model\nopenai/gpt-6.1-sol\n--prompt\n# Task: x\n"
            );
            let launched = current_pane(&window).unwrap();
            let tab = window.panes.borrow()[&launched].current().unwrap();
            assert_eq!(tab.terminal.running_program().as_deref(), Some("opencode"));
            wait_until(|| {
                panel::refresh(&shared);
                panel::sorted_agents(&shared).iter().any(|(t, agent)| {
                    Rc::ptr_eq(t, &tab) && agent.program.as_deref() == Some("opencode")
                })
            });
            window.close_confirmed.set(true);
            window.window.close();
        },
    );
}

/// The toggle labelled `label` inside `root`.
fn toggle(root: &gtk::Widget, label: &str) -> Option<gtk::ToggleButton> {
    if let Some(toggle) = root.downcast_ref::<gtk::ToggleButton>()
        && toggle.label().as_deref() == Some(label)
    {
        return Some(toggle.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = toggle(&widget, label) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn skills_commands_and_collections_are_picked_by_clicking() {
    isolated(
        "skills_commands_and_collections_are_picked_by_clicking",
        || {
            let _ = application();
            let home = crate::dirs::home_dir();
            for (path, text) in [
                (
                    ".agents/skills/tdd/SKILL.md",
                    "---\nname: tdd\ndescription: Test first\n---\n",
                ),
                (".agents/skills/grill/SKILL.md", "---\nname: grill\n---\n"),
                (".claude/commands/review.md", "Review the diff\n"),
            ] {
                fs::create_dir_all(home.join(path).parent().unwrap()).unwrap();
                fs::write(home.join(path), text).unwrap();
            }
            crate::mcp::save_own(r#"{"mcpServers":{"db":{"command":"db-mcp"}}}"#).unwrap();
            let nothing = super::requests::Picker::new(&home, &[], &[], &[], true, None);
            assert!(nothing.skills().is_empty() && nothing.collection().is_none());

            // A collection made in Settings ▸ Tasks, by clicking.
            let page = super::requests::collections_page();
            fn find<W: IsA<gtk::Widget>>(root: &gtk::Widget, ok: &dyn Fn(&W) -> bool) -> Option<W> {
                if let Some(w) = root.downcast_ref::<W>()
                    && ok(w)
                {
                    return Some(w.clone());
                }
                let mut child = root.first_child();
                while let Some(widget) = child {
                    if let Some(found) = find(&widget, ok) {
                        return Some(found);
                    }
                    child = widget.next_sibling();
                }
                None
            }
            find::<gtk::Button>(&page, &|b| b.label().as_deref() == Some("New collection"))
                .unwrap()
                .emit_clicked();
            let name = find::<gtk::Entry>(&page, &|_| true).unwrap();
            name.set_text("C++");
            let tdd = toggle(&page, "tdd").unwrap();
            tdd.set_active(true);
            assert!(tdd.has_css_class("soi-chip"), "chosen toggles are styled");
            toggle(&page, "/review").unwrap().set_active(true);
            toggle(&page, "db").unwrap().set_active(true);
            find::<gtk::CheckButton>(&page, &|c| {
                c.label().as_deref() == Some("Default for new tasks")
            })
            .unwrap()
            .set_active(true);
            let list = crate::collections::load();
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].name, "C++");
            assert_eq!(list[0].skills, ["tdd"]);
            assert_eq!(list[0].commands, ["review"]);
            assert_eq!(list[0].mcps, ["db"]);
            assert!(list[0].default);
            let dropdown = find::<gtk::DropDown>(&page, &|_| true).unwrap();
            let names = dropdown.model().and_downcast::<gtk::StringList>().unwrap();
            assert_eq!(names.string(0).as_deref(), Some("C++ (default)"));

            // A second one is named apart from the first.
            find::<gtk::Button>(&page, &|b| b.label().as_deref() == Some("New collection"))
                .unwrap()
                .emit_clicked();
            assert_eq!(dropdown.selected(), 1);
            let name = find::<gtk::Entry>(&page, &|_| true).unwrap();
            assert_eq!(name.text(), "New collection 2");
            name.set_text("Terraform");
            let list = crate::collections::load();
            assert_eq!(list.len(), 2);
            assert_eq!(list[0].name, "C++");
            assert_eq!(list[1].name, "Terraform");
            assert!(list[1].skills.is_empty());
            assert_eq!(names.string(1).as_deref(), Some("Terraform"));

            // The page opens on the default, wherever it is in the list.
            let mut list = crate::collections::load();
            crate::collections::set_default(&mut list, Some(1));
            crate::collections::save(&list).unwrap();
            let reopened = super::requests::collections_page();
            let shown = find::<gtk::DropDown>(&reopened, &|_| true).unwrap();
            assert_eq!(shown.selected(), 1);
            crate::collections::set_default(&mut list, Some(0));
            crate::collections::save(&list).unwrap();

            // The default is chosen for a new task, toggles and all.
            let default = crate::collections::default_name(&crate::collections::load());
            let picker =
                super::requests::Picker::new(&home, &[], &[], &[], true, default.as_deref());
            assert_eq!(picker.collection().as_deref(), Some("C++"));
            assert_eq!(picker.skills(), ["tdd"]);
            assert_eq!(picker.commands(), ["review"]);
            assert_eq!(picker.mcps(), ["db"]);
            toggle(&picker.widget.clone().upcast(), "grill")
                .unwrap()
                .set_active(true);
            assert_eq!(picker.skills(), ["grill", "tdd"]);
            // Chosen ones come first.
            let first = toggle(&picker.widget.clone().upcast(), "tdd")
                .unwrap()
                .parent()
                .and_downcast::<gtk::FlowBoxChild>()
                .unwrap();
            toggle(&picker.widget.clone().upcast(), "grill")
                .unwrap()
                .set_active(false);
            assert_eq!(first.index(), 0, "tdd, chosen, before grill");
            // Task details keep what the task has, not the default.
            let saved = super::requests::Picker::new(&home, &["gone".into()], &[], &[], true, None);
            assert_eq!(saved.skills(), ["gone"]);
            assert!(saved.commands().is_empty());
        },
    );
}
