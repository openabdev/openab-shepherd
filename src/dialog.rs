//! Text parser for the kiro-cli permission dialog.
//!
//! The backend reports only `blocked`/`permission`; the dialog itself exists only
//! as screen text. The layout below was measured on kiro-cli 3.1.0 and 3.3.0 (V3
//! engine) for a shell tool call; 3.3.0 also for `fs_write` (edit and new file),
//! `fs_read` (a read outside the workspace), `mcp` and `web_fetch`, which share it. Anything else is refused rather than guessed. The OSC 7501
//! `kind` is `permission` for every tool, so it never selects a rule here.
//!
//! ```text
//!  Create an empty marker file requires approval
//!  shell → touch shepherd_marker.txt
//!
//!  ❯ Allow once
//!    Deny once
//!    Create allow rule to approve future similar actions
//!    Create deny rule to block future similar actions
//! ────────────────────────────────────────────────────
//! ```

pub const TITLE_SUFFIX: &str = "requires approval";
pub const COMMAND_ARROW: &str = " → ";
pub const CURSOR: char = '❯';

/// Tool names (the text before the arrow) whose dialog layout was measured.
/// Any other name is refused.
pub const TOOLS: [&str; 5] = ["shell", "fs_write", "fs_read", "mcp", "web_fetch"];

/// The four options, in screen order. Only the first two can be chosen.
pub const OPTION_ALLOW_ONCE: &str = "Allow once";
pub const OPTION_DENY_ONCE: &str = "Deny once";
const OPTION_ALLOW_RULE_PREFIX: &str = "Create allow rule";
const OPTION_DENY_RULE_PREFIX: &str = "Create deny rule";

/// The choices `answer_dialog` accepts. Rule options are not representable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    AllowOnce,
    DenyOnce,
}

impl Choice {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "allow_once" => Some(Self::AllowOnce),
            "deny_once" => Some(Self::DenyOnce),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AllowOnce => "allow_once",
            Self::DenyOnce => "deny_once",
        }
    }

    /// The option's position in the dialog.
    pub fn index(self) -> usize {
        match self {
            Self::AllowOnce => 0,
            Self::DenyOnce => 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AllowOnce => OPTION_ALLOW_ONCE,
            Self::DenyOnce => OPTION_DENY_ONCE,
        }
    }
}

/// One parsed dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    /// The `... requires approval` line, trimmed.
    pub title: String,
    /// The `<tool> → <command>` line, trimmed.
    pub command: String,
    /// The tool name before the arrow, one of [`TOOLS`].
    pub tool: String,
    /// The four option labels, cursor removed.
    pub options: Vec<String>,
    /// Index of the option under `❯`.
    pub cursor: usize,
}

/// Parse the one permission dialog on the screen. Fails when there is none,
/// when more than one parses, or when the layout differs from the measured one.
pub fn parse(screen: &str) -> Result<Dialog, String> {
    let lines: Vec<&str> = screen.lines().collect();
    let mut found = Vec::new();
    let mut last_error = None;
    for (index, line) in lines.iter().enumerate() {
        if !line.trim_end().ends_with(TITLE_SUFFIX) {
            continue;
        }
        match parse_block(&lines, index) {
            Ok(dialog) => found.push(dialog),
            Err(err) => last_error = Some(err),
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(last_error
            .unwrap_or_else(|| format!("no line ending in {TITLE_SUFFIX:?} on the screen"))),
        n => Err(format!(
            "{n} permission dialogs parsed on the screen; expected one"
        )),
    }
}

fn parse_block(lines: &[&str], title_index: usize) -> Result<Dialog, String> {
    let title = lines[title_index].trim().to_string();
    let command = lines
        .get(title_index + 1)
        .map(|line| line.trim())
        .unwrap_or_default();
    if !command.contains(COMMAND_ARROW) {
        return Err(format!(
            "the line after {title:?} is not \"<tool> → <command>\": {command:?}"
        ));
    }

    let tool = command
        .split_once(COMMAND_ARROW)
        .map(|(tool, _)| tool.trim())
        .unwrap_or_default();
    if !TOOLS.contains(&tool) {
        return Err(format!(
            "unsupported tool {tool:?} in {command:?}; measured tools are {TOOLS:?}"
        ));
    }

    // Blank lines before the options are skipped, as before. A non-blank line
    // that is not the first option is a continuation of a wrapped command, which
    // was not measured.
    let mut next = title_index + 2;
    while lines.get(next).is_some_and(|line| line.trim().is_empty()) {
        next += 1;
    }
    if let Some(line) = lines.get(next).map(|line| line.trim()) {
        if line.strip_prefix(CURSOR).unwrap_or(line).trim() != OPTION_ALLOW_ONCE {
            return Err(format!(
                "wrapped command: the line after {command:?} is {line:?}, not the options; \
                 a command that wraps is refused"
            ));
        }
    }
    let block: Vec<&str> = lines.iter().skip(next).take(4).copied().collect();
    if block.len() < 4 {
        return Err(format!(
            "expected four option lines after {title:?}, found {}: {block:?}",
            block.len()
        ));
    }

    let mut options = Vec::with_capacity(4);
    let mut cursors = Vec::new();
    for (index, line) in block.iter().enumerate() {
        let trimmed = line.trim();
        let label = match trimmed.strip_prefix(CURSOR) {
            Some(rest) => {
                cursors.push(index);
                rest.trim()
            }
            None => trimmed,
        };
        options.push(label.to_string());
    }
    let expected = options.len() == 4
        && options[0] == OPTION_ALLOW_ONCE
        && options[1] == OPTION_DENY_ONCE
        && options[2].starts_with(OPTION_ALLOW_RULE_PREFIX)
        && options[3].starts_with(OPTION_DENY_RULE_PREFIX);
    if !expected {
        return Err(format!(
            "options after {title:?} are not [{OPTION_ALLOW_ONCE:?}, {OPTION_DENY_ONCE:?}, \
             \"{OPTION_ALLOW_RULE_PREFIX}...\", \"{OPTION_DENY_RULE_PREFIX}...\"]: {options:?}"
        ));
    }
    if let Some(after) = lines.get(next + 4) {
        let after = after.trim();
        if !(after.is_empty() || after.starts_with('─')) {
            return Err(format!("unexpected line after the four options: {after:?}"));
        }
    }
    let &[cursor] = cursors.as_slice() else {
        return Err(format!(
            "expected one {CURSOR} cursor among the options, found {}",
            cursors.len()
        ));
    };
    Ok(Dialog {
        title,
        command: command.to_string(),
        tool: tool.to_string(),
        options,
        cursor,
    })
}

/// Fixtures from the kiro-cli 3.1.0 probe (`hc read` of a blocked pane).
#[cfg(test)]
pub mod fixtures {
    pub const PROBE_HEAD: &str = "  Use the shell tool to run exactly this command in the current directory and nothing else: touch shepherd_marker.txt

↓ Shell touch shepherd_marker.txt
    ╰ description=Create an empty marker file, cwd=/private<probe-dir>, run_in_background=false

────────────────────────────────────────────────────────────────────────
 Create an empty marker file requires approval
 shell → touch shepherd_marker.txt

";
    pub const OPTIONS_ON_ALLOW: &str = " ❯ Allow once
   Deny once
   Create allow rule to approve future similar actions
   Create deny rule to block future similar actions
";
    pub const OPTIONS_ON_DENY: &str = "   Allow once
 ❯ Deny once
   Create allow rule to approve future similar actions
   Create deny rule to block future similar actions
";
    pub const PROBE_TAIL: &str =
        "────────────────────────────────────────────────────────────────────────
 esc to close · ↑↓ to navigate · ↵ to select · Tab to edit
[hc] incomplete: older output may be missing
";

    /// The dialog with the cursor on Allow once (as first shown).
    pub fn dialog_on_allow() -> String {
        format!("{PROBE_HEAD}{OPTIONS_ON_ALLOW}{PROBE_TAIL}")
    }

    /// The dialog after one `down`.
    pub fn dialog_on_deny() -> String {
        format!("{PROBE_HEAD}{OPTIONS_ON_DENY}{PROBE_TAIL}")
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn parses_probe_dialog_with_cursor_on_allow_once() {
        let dialog = parse(&dialog_on_allow()).unwrap();
        assert_eq!(
            dialog.title,
            "Create an empty marker file requires approval"
        );
        assert_eq!(dialog.command, "shell → touch shepherd_marker.txt");
        assert_eq!(dialog.options[0], "Allow once");
        assert_eq!(dialog.options[1], "Deny once");
        assert_eq!(dialog.cursor, 0);
    }

    #[test]
    fn parses_cursor_on_deny_once() {
        assert_eq!(parse(&dialog_on_deny()).unwrap().cursor, 1);
    }

    #[test]
    fn refuses_screen_without_dialog() {
        let err = parse("• Rejected touch shepherd_marker.txt\n").unwrap_err();
        assert!(err.contains("requires approval"), "{err}");
    }

    #[test]
    fn refuses_missing_option() {
        let screen = format!(
            "{PROBE_HEAD} ❯ Allow once\n   Create allow rule to approve future similar actions\n   Create deny rule to block future similar actions\n   Something else\n{PROBE_TAIL}"
        );
        let err = parse(&screen).unwrap_err();
        assert!(err.contains("options after"), "{err}");
    }

    #[test]
    fn refuses_extra_option_line() {
        let screen =
            format!("{PROBE_HEAD}{OPTIONS_ON_ALLOW}   Always allow everything\n{PROBE_TAIL}");
        let err = parse(&screen).unwrap_err();
        assert!(err.contains("unexpected line"), "{err}");
    }

    #[test]
    fn refuses_no_cursor_or_two_cursors() {
        let none = OPTIONS_ON_ALLOW.replace('❯', " ");
        let err = parse(&format!("{PROBE_HEAD}{none}{PROBE_TAIL}")).unwrap_err();
        assert!(err.contains("found 0"), "{err}");
        let two = OPTIONS_ON_ALLOW.replace("   Deny once", " ❯ Deny once");
        let err = parse(&format!("{PROBE_HEAD}{two}{PROBE_TAIL}")).unwrap_err();
        assert!(err.contains("found 2"), "{err}");
    }

    #[test]
    fn refuses_missing_command_line() {
        let screen = dialog_on_allow().replace(" shell → touch shepherd_marker.txt\n", "");
        assert!(parse(&screen).is_err());
    }

    #[test]
    fn refuses_two_dialogs() {
        let screen = format!("{}{}", dialog_on_allow(), dialog_on_allow());
        let err = parse(&screen).unwrap_err();
        assert!(err.contains("2 permission dialogs"), "{err}");
    }

    #[test]
    fn choice_accepts_only_the_two_once_options() {
        assert_eq!(Choice::parse("allow_once"), Some(Choice::AllowOnce));
        assert_eq!(Choice::parse("deny_once"), Some(Choice::DenyOnce));
        for other in [
            "allow_rule",
            "deny_rule",
            "create_allow_rule",
            "Allow once",
            "2",
            "",
        ] {
            assert_eq!(Choice::parse(other), None, "{other}");
        }
    }
}

#[cfg(test)]
mod measured_tests {
    use super::*;

    const FS_WRITE_1: &str = include_str!("../tests/fixtures/kiro-3.3.0/fs_write-1.screen.txt");
    const FS_WRITE_2: &str = include_str!("../tests/fixtures/kiro-3.3.0/fs_write-2.screen.txt");
    const MCP_1: &str = include_str!("../tests/fixtures/kiro-3.3.0/mcp-1.screen.txt");
    const WEB_FETCH_1: &str = include_str!("../tests/fixtures/kiro-3.3.0/web_fetch-1.screen.txt");
    const WEB_SEARCH_1: &str = include_str!("../tests/fixtures/kiro-3.3.0/web_search-1.screen.txt");
    const WRAPPED_1: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/shell_wrapped80-1.screen.txt");
    const WRAPPED_2: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/shell_wrapped80-2.screen.txt");
    const WRAPPED_3: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/shell_wrapped80-3.screen.txt");
    const LONG_130: &str = include_str!("../tests/fixtures/kiro-3.3.0/shell_long130-1.screen.txt");
    const FS_WRITE_NEW: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/fs_write_new-1.screen.txt");
    const FS_READ: &str = include_str!("../tests/fixtures/kiro-3.3.0/fs_read_outside-1.screen.txt");
    const MCP_ARGS: &str = include_str!("../tests/fixtures/kiro-3.3.0/mcp_args-1.screen.txt");
    const FETCH_DOWN: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/web_fetch-down-1.screen.txt");
    const FETCH_ESC: &str = include_str!("../tests/fixtures/kiro-3.3.0/web_fetch-esc-1.screen.txt");
    const FETCH_SECOND: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/web_fetch-parallel-2.screen.txt");
    const SEARCH_FIRST: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/web_search-parallel-1.screen.txt");
    const SEARCH_ESC: &str =
        include_str!("../tests/fixtures/kiro-3.3.0/web_search-esc-1.screen.txt");

    /// (fixture, tool, cursor) for the measured accepted dialogs.
    fn accepted() -> [(&'static str, &'static str, usize); 5] {
        [
            (FS_READ, "fs_read", 0),
            (FS_WRITE_1, "fs_write", 0),
            (FS_WRITE_2, "fs_write", 1),
            (MCP_1, "mcp", 0),
            (WEB_FETCH_1, "web_fetch", 0),
        ]
    }

    #[test]
    fn accepts_measured_3_3_0_dialogs_and_records_the_tool() {
        for (screen, tool, cursor) in accepted() {
            let dialog = parse(screen).unwrap();
            assert_eq!(dialog.tool, tool);
            assert_eq!(dialog.cursor, cursor);
            assert!(dialog.command.starts_with(&format!("{tool} → ")));
        }
    }

    #[test]
    fn accepts_the_new_measured_dialogs() {
        for (screen, title, command) in [
            (
                FS_WRITE_NEW,
                "Write File requires approval",
                "fs_write → new.txt",
            ),
            (
                FS_READ,
                "Read File requires approval",
                "fs_read → /private/etc/hosts",
            ),
            (
                MCP_ARGS,
                "probe_ping requires approval",
                "mcp → probe_mcp/probe_ping",
            ),
            (
                FETCH_DOWN,
                "Fetch URL requires approval",
                "web_fetch → example.com",
            ),
            (
                FETCH_ESC,
                "Fetch URL requires approval",
                "web_fetch → example.com",
            ),
            (
                FETCH_SECOND,
                "Fetch URL requires approval",
                "web_fetch → example.com",
            ),
        ] {
            let dialog = parse(screen).unwrap();
            assert_eq!(dialog.title, title);
            assert_eq!(dialog.command, command);
            assert_eq!(dialog.cursor, 0);
        }
    }

    #[test]
    fn fs_read_is_accepted_at_every_cursor_row() {
        // Only row 0 was measured; the frame is the shared one, so the other rows
        // are the same screen with the cursor moved (built here, not measured).
        let options = [
            "Allow once",
            "Deny once",
            "Create allow rule to approve future similar actions",
            "Create deny rule to block future similar actions",
        ];
        let measured = options
            .iter()
            .enumerate()
            .map(|(index, label)| format!("{}{label}\n", if index == 0 { " ❯ " } else { "   " }))
            .collect::<String>();
        assert!(FS_READ.contains(&measured));
        for row in 0..4 {
            let moved = options
                .iter()
                .enumerate()
                .map(|(index, label)| {
                    format!("{}{label}\n", if index == row { " ❯ " } else { "   " })
                })
                .collect::<String>();
            let screen = FS_READ.replacen(&measured, &moved, 1);
            let dialog = parse(&screen).unwrap();
            assert_eq!(dialog.tool, "fs_read");
            assert_eq!(dialog.cursor, row, "{screen}");
        }
    }

    #[test]
    fn fs_read_is_on_the_allowlist() {
        assert!(TOOLS.contains(&"fs_read"));
        let dialog = parse(FS_READ).unwrap();
        assert_eq!(dialog.tool, "fs_read");
    }

    #[test]
    fn refuses_web_search_in_every_measured_capture() {
        for screen in [SEARCH_FIRST, SEARCH_ESC] {
            let err = parse(screen).unwrap_err();
            assert_eq!(
                err,
                "the line after \"web_search requires approval\" is not \"<tool> → <command>\": \"web_search\""
            );
        }
    }

    #[test]
    fn refuses_every_wrapped_shell_with_the_dedicated_reason() {
        for (screen, command, next) in [
            (
                WRAPPED_2,
                "shell → echo long_argument_segment_one long_argument_segment_two",
                "long_argument_segment_three long_argument_segment_four",
            ),
            (
                WRAPPED_3,
                "shell → echo long_argument_segment_one long_argument_segment_two",
                "long_argument_segment_three long_argument_segment_four",
            ),
            (
                LONG_130,
                "shell → echo seg_one seg_two seg_three seg_four seg_five seg_six seg_seven seg_eight seg_nine seg_ten seg_eleven seg_twelve",
                "seg_thirteen seg_fourteen seg_fifteen seg_sixteen seg_seventeen > marker_long.txt",
            ),
        ] {
            let err = parse(screen).unwrap_err();
            assert_eq!(
                err,
                format!(
                    "wrapped command: the line after {command:?} is {next:?}, not the options; a command that wraps is refused"
                )
            );
        }
    }

    #[test]
    fn the_second_dialog_of_a_turn_is_parsed_on_its_own() {
        // After the first answer the screen holds only the next dialog. Here the
        // first was a refused web_search and the second an accepted web_fetch;
        // the earlier tool call remains only as transcript text above the rule.
        assert!(parse(SEARCH_FIRST).is_err());
        let second = parse(FETCH_SECOND).unwrap();
        assert_eq!(second.tool, "web_fetch");
        assert_eq!(second.command, "web_fetch → example.com");
        assert_eq!(second.cursor, 0);
    }

    #[test]
    fn records_shell_tool() {
        assert_eq!(parse(&fixtures::dialog_on_allow()).unwrap().tool, "shell");
    }

    #[test]
    fn refuses_web_search_without_arrow() {
        let err = parse(WEB_SEARCH_1).unwrap_err();
        assert!(err.contains("web_search requires approval"), "{err}");
        assert!(err.contains("not \"<tool> → <command>\""), "{err}");
    }

    #[test]
    fn refuses_wrapped_shell_command_explicitly() {
        let err = parse(WRAPPED_1).unwrap_err();
        assert!(err.contains("wrapped command"), "{err}");
    }

    #[test]
    fn refuses_unknown_tool_naming_it() {
        let screen = FS_WRITE_1.replace("fs_write → note.txt", "use_aws → s3 ls");
        let err = parse(&screen).unwrap_err();
        assert!(err.contains("unsupported tool \"use_aws\""), "{err}");
    }

    #[test]
    fn refuses_every_unmeasured_or_unknown_tool_name() {
        for tool in [
            "use_aws",
            "subagent",
            "knowledge",
            "todo",
            "thinking",
            "unknown_tool",
        ] {
            let screen = FS_WRITE_1.replace("fs_write → note.txt", &format!("{tool} → target"));
            let err = parse(&screen).unwrap_err();
            assert!(
                err.contains(&format!("unsupported tool {tool:?}")),
                "tool={tool}: {err}"
            );
        }
    }

    #[test]
    fn refuses_question_or_auth_like_non_approval_layouts() {
        let question = "Choose a region?\n1. us-east-1\n2. us-west-2\n";
        assert!(parse(question).is_err());

        // Non-approval prompt that still contains "requires approval" and an allowlisted tool
        // must fail at the options check (Continue/Cancel != Yes/Trust/No), not the tool check.
        let allowlisted_auth = "\
Authentication requires approval
shell → login
❯ Continue
  Cancel
";
        let err = parse(allowlisted_auth).unwrap_err();
        assert!(
            !err.contains("unsupported tool") && !err.contains("no dialog"),
            "expected layout/options refusal, got: {err}"
        );

        let auth_prompt = "\
Authentication requires approval
auth → login
❯ Continue
  Cancel
";
        assert!(parse(auth_prompt).is_err());
    }

    #[test]
    fn still_accepts_zero_or_extra_blank_lines_before_options() {
        let none = FS_WRITE_1.replace("fs_write → note.txt\n\n", "fs_write → note.txt\n");
        assert!(parse(&none).is_ok());
        let two = FS_WRITE_1.replace("fs_write → note.txt\n\n", "fs_write → note.txt\n\n\n");
        assert!(parse(&two).is_ok());
    }
}
