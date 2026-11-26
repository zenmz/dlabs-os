//! Which agy tool calls a session may run, decided by tool NAME from the neutral tool names in `SessionSpec::tools`; an unknown name is refused whatever kind it reports.

pub const DEFAULT_TOOLS: &[&str] = &["Read", "Write", "Edit"];

/// agy's planning/bookkeeping tools touch nothing outside the conversation.
pub const INTERNAL: &[&str] = &["update_steps", "finish", "wait", "wait_5_seconds", "ask_question", "list_permissions"];

const READ: &[&str] = &["read_file", "view_file", "list_dir", "find_by_name", "grep_search", "list_resources", "read_resource"];
// ACP and print mode name the same tools differently (edit_file/write_file vs replace_file_content/write_to_file)
const WRITE: &[&str] = &[
    "write_file",
    "edit_file",
    "write_to_file",
    "replace_file_content",
    "multi_replace_file_content",
    "sed_file",
    "notebook_edit",
    "delete_file",
    "move_file",
];
const EXECUTE: &[&str] = &["run_command", "send_command_input", "command_status", "notebook_execution"];
const WEB_FETCH: &[&str] = &["read_url_content"];
const WEB_SEARCH: &[&str] = &["search_web"];

const NEEDS: &[(&[&str], &[&str])] = &[
    (READ, &["Read", "Glob", "Grep"]),
    (WRITE, &["Write", "Edit"]),
    (EXECUTE, &["Bash"]),
    (WEB_FETCH, &["WebFetch"]),
    (WEB_SEARCH, &["WebSearch"]),
];

pub fn is_internal(name: &str) -> bool {
    INTERNAL.contains(&name)
}

/// agy names MCP tools `mcp_{server}_{tool}`; the longest matching server name wins.
pub fn mcp_server_of<'a>(tool_name: &str, servers: &[&'a str]) -> Option<&'a str> {
    let mut sorted: Vec<&'a str> = servers.to_vec();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));
    sorted.into_iter().find(|server| tool_name.starts_with(&format!("mcp_{server}_")))
}

/// The kind agy reports is never trusted on its own: browser, image, subagent, schedule and other tools stay refused.
pub fn allows(tools: Option<&[String]>, mcp_servers: &[&str], name: &str) -> bool {
    if name.starts_with("mcp_") {
        return mcp_server_of(name, mcp_servers).is_some();
    }
    if is_internal(name) {
        return true;
    }
    let granted = |tool: &str| match tools {
        None => DEFAULT_TOOLS.contains(&tool),
        Some(list) => list.iter().any(|t| t == tool),
    };
    NEEDS
        .iter()
        .find(|(names, _)| names.contains(&name))
        .is_some_and(|(_, needed)| needed.iter().any(|t| granted(t)))
}

/// A change to files: by name, and by kind for anything that reports itself as one.
pub fn is_write(name: &str, kind: Option<&str>) -> bool {
    WRITE.contains(&name) || EXECUTE.contains(&name) || matches!(kind, Some("edit" | "delete" | "move"))
}
