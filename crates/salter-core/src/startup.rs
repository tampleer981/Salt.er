//! The command line options of the app and the command that starts it at sign-in.

/// Starts the app in the notification area without opening the flyout.
pub const BACKGROUND: &str = "--background";

/// Whether the arguments contain [`BACKGROUND`] (case-insensitive).
pub fn is_background<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> bool {
    args.into_iter().any(|arg| arg.as_ref().eq_ignore_ascii_case(BACKGROUND))
}

/// Builds the sign-in command line: the quoted executable path followed by [`BACKGROUND`]. Returns `None` for a
/// path that is blank or cannot be quoted.
pub fn sign_in_command(executable: &str) -> Option<String> {
    (!executable.trim().is_empty() && !executable.contains('"')).then(|| format!("\"{executable}\" {BACKGROUND}"))
}

/// Reads the executable path from a command line: the leading quoted string or the first token.
pub fn executable_path(command: &str) -> Option<&str> {
    let text = command.trim_start();
    let path = match text.strip_prefix('"') {
        Some(rest) => &rest[..rest.find('"')?],
        None => text.split([' ', '\t']).next()?,
    };
    (!path.trim().is_empty()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_flag_is_detected() {
        assert!(is_background(["--background"]));
        assert!(is_background(["x", "--BACKGROUND"]));
        assert!(!is_background(["--backgrounded", "background"]));
        assert!(!is_background(Vec::<String>::new()));
    }

    #[test]
    fn sign_in_command_quotes_the_path() {
        assert_eq!(
            sign_in_command(r"C:\My Apps\Salter.App.exe").as_deref(),
            Some("\"C:\\My Apps\\Salter.App.exe\" --background")
        );
        assert_eq!(sign_in_command(" "), None);
        assert_eq!(sign_in_command("C:\\a\"b.exe"), None);
    }

    #[test]
    fn executable_path_reads_the_first_token() {
        assert_eq!(executable_path(r#""C:\My Apps\a.exe" --background"#), Some(r"C:\My Apps\a.exe"));
        assert_eq!(executable_path(r"  C:\a.exe --background"), Some(r"C:\a.exe"));
        assert_eq!(executable_path(r"C:\a.exe"), Some(r"C:\a.exe"));
        for none in ["", "   ", "\"\"", "\"C:\\unclosed", "\"  \" x"] {
            assert_eq!(executable_path(none), None, "{none}");
        }
    }
}
