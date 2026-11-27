use std::collections::HashMap;

/// Gate for Claude Code's `PreToolUse` hook. This version always allows: empty stdout and
/// exit 0 for any input. Exit 2 would block the tool call, so nothing here may fail.
pub fn run_pre_tool_use(_stdin: &str, _env: &HashMap<String, String>) -> (String, i32) {
    (String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_always_allows() {
        let env = HashMap::new();
        for input in [r#"{"tool_name":"Bash","tool_input":{"command":"cargo test"}}"#, "", "{bad"] {
            assert_eq!(run_pre_tool_use(input, &env), (String::new(), 0));
        }
    }
}
