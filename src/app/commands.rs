use crate::app::App;
use crate::app::shell::{self, BUILTINS, Host, Shell};

/// Runs one client command: `Ok` carries the reply, `Err` the message reported to the client.
pub fn dispatch<D: Host + AsMut<App>>(data: &mut D, command: &str) -> Result<String, String> {
    let bound = data.shell().map(Shell::bound_verbs).unwrap_or_default();
    match command {
        "help" => {
            let mut entries: Vec<(&str, &str)> = BUILTINS.iter().map(|b| (b.verb, b.description)).collect();
            entries.extend(bound.iter().map(|v| (v.name(), v.description())));
            Ok(shell::help(&entries))
        }
        "kill" => {
            data.as_mut().signal.stop();
            Ok(String::new())
        }
        "status" => Ok(match data.shell() {
            Some(s) => s.status(data),
            None => shell::status(&[]),
        }),
        _ => match bound.into_iter().find(|v| v.name() == command) {
            Some(verb) => {
                Shell::run(data, verb);
                Ok(String::new())
            }
            None => {
                ::log::error!("ipc: unknown command '{command}'");
                Err(format!("unknown command '{command}'\n"))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calloop::EventLoop;

    fn app() -> App {
        let event_loop: EventLoop<App> = EventLoop::try_new().unwrap();
        App { signal: event_loop.get_signal(), services: None }
    }

    #[test]
    fn dispatch_builtins() {
        let mut app = app();
        assert!(dispatch(&mut app, "help").unwrap().contains("  status  show the open modules"));
        assert_eq!(dispatch(&mut app, "bogus"), Err("unknown command 'bogus'\n".into()));
        assert!(dispatch(&mut app, "status").unwrap().starts_with("open: "));
    }

    struct WithShell {
        app: App,
        shell: Shell<WithShell>,
        open: bool,
    }

    impl Host for WithShell {
        fn shell(&self) -> Option<&Shell<WithShell>> {
            Some(&self.shell)
        }
    }

    impl AsMut<App> for WithShell {
        fn as_mut(&mut self) -> &mut App {
            &mut self.app
        }
    }

    #[test]
    fn shell_verbs_over_ipc() {
        let mut shell = Shell::new();
        shell.bind(crate::app::shell::ShellVerb::LauncherGlobal, |d: &mut WithShell| d.open = !d.open);
        shell.track("launcher", |d: &WithShell| d.open);
        let mut data = WithShell { app: app(), shell, open: false };
        assert_eq!(dispatch(&mut data, "launcher global"), Ok(String::new()), "a bound verb answers nothing");
        assert!(data.open, "and runs its binding");
        assert!(dispatch(&mut data, "status").unwrap().ends_with("open: launcher\n"), "status lists open modules");
        assert!(
            dispatch(&mut data, "help").unwrap().contains("launcher global  toggle the launcher, searching from /")
        );
        assert_eq!(
            dispatch(&mut data, "logout"),
            Err("unknown command 'logout'\n".into()),
            "an unbound verb is unknown"
        );
    }
}
