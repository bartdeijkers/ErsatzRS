use std::path::{Path, PathBuf};

/// A stored Lua or Python schedule path followed by its positional arguments.
///
/// Quoting groups whitespace; backslashes remain literal so Windows paths survive.
/// Keep the native editor's single-quote support alongside upstream double quotes.
/// This is tokenization only: no shell, expansion or process execution is involved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptedScheduleCommand {
    /// The unquoted script filename.
    pub file: String,
    /// Positional arguments supplied to Lua's `arg` or Python's `sys.argv`.
    pub arguments: Vec<String>,
}

impl ScriptedScheduleCommand {
    /// Select the runtime from the unquoted filename, ignoring any arguments.
    #[must_use]
    pub fn is_python(&self) -> bool {
        Path::new(&self.file)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
    }

    /// Check explicit host paths without executing the interpreter or script.
    ///
    /// # Errors
    /// Rejects missing files, relative host paths and canonical paths outside the trusted root.
    pub fn python_paths_in(
        &self,
        root: &Path,
        interpreter: &Path,
    ) -> Result<(PathBuf, PathBuf), &'static str> {
        if !root.is_absolute() || !root.is_dir() {
            return Err("Configure an absolute, trusted Python schedule directory");
        }
        if !interpreter.is_absolute() || !interpreter.is_file() {
            return Err("Set ERSATZRS_PYTHON to the absolute interpreter path");
        }
        let root = root
            .canonicalize()
            .map_err(|_| "Python schedule directory unavailable")?;
        let path = root
            .join(&self.file)
            .canonicalize()
            .map_err(|_| "Python schedule file unavailable")?;
        if !self.is_python()
            || !path.starts_with(&root)
            || !path.is_file()
            || path
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("py"))
        {
            return Err("Python schedule must be a .py file inside the trusted directory");
        }
        Ok((interpreter.to_owned(), path))
    }

    /// Parse a stored schedule command, rejecting empty paths and unclosed quotes.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let mut tokens = Vec::new();
        let mut token = String::new();
        let mut quote = None;
        let mut started = false;
        for ch in value.chars() {
            if let Some(delimiter) = quote {
                if ch == delimiter {
                    quote = None;
                } else {
                    token.push(ch);
                }
            } else if ch == '"' || (ch == '\'' && !started) {
                quote = Some(ch);
                started = true;
            } else if ch.is_whitespace() {
                if started {
                    tokens.push(std::mem::take(&mut token));
                    started = false;
                }
            } else {
                token.push(ch);
                started = true;
            }
        }
        if quote.is_some() {
            return None;
        }
        if started {
            tokens.push(token);
        }
        let mut tokens = tokens.into_iter();
        let file = tokens.next().filter(|file| !file.is_empty())?;
        Some(Self {
            file,
            arguments: tokens.collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ScriptedScheduleCommand;

    #[test]
    fn scripted_language_uses_only_the_filename_extension() {
        assert!(
            ScriptedScheduleCommand::parse(r#""series schedule.PY" data.lua"#)
                .unwrap()
                .is_python()
        );
        assert!(!ScriptedScheduleCommand::parse("series.lua data.py")
            .unwrap()
            .is_python());
    }

    #[test]
    fn scripted_command_keeps_windows_paths_and_literal_arguments() {
        let command = ScriptedScheduleCommand::parse(
            r#""C:\Synthetic Scripts\schedule.lua" --title="two words" "" '$HOME' literal\path O'Brien"#,
        ).unwrap();
        assert_eq!(command.file, r"C:\Synthetic Scripts\schedule.lua");
        assert_eq!(
            command.arguments,
            ["--title=two words", "", "$HOME", r"literal\path", "O'Brien"]
        );
    }

    #[test]
    fn scripted_command_rejects_missing_path_or_incomplete_quote() {
        for value in [
            "",
            " \t",
            "\"\" ignored",
            "'' ignored",
            "\"unfinished",
            "file.lua 'unfinished",
        ] {
            assert!(ScriptedScheduleCommand::parse(value).is_none(), "{value:?}");
        }
    }
}
