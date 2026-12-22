//! PR 是哪个工具写的。AI 自己报名字，这里把常见写法统一成一个名字。

const KNOWN: &[(&str, &[&str])] = &[
    ("Claude Code", &["claude"]),
    ("Codex", &["codexcli", "openaicodex"]),
    ("Google Antigravity", &["antigravity", "agy"]),
    ("Gemini CLI", &["gemini"]),
    ("Cursor", &["cursorcli", "cursoragent"]),
    ("OpenCode", &[]),
    ("CodeBuddy", &["codebuddycode"]),
    ("Codeg", &["codegcli", "codegapp"]),
    ("Cline", &[]),
    ("Command Code", &[]),
    ("DeepSeek Harness", &["deepseek"]),
    ("Grok", &["grokcli", "grokbuild"]),
    ("Hermes Agent", &["hermes"]),
    ("Kimi Code", &["kimi", "kimicli"]),
    ("Kiro", &["kirocli"]),
    ("MiniMax Code", &["minimax"]),
    ("OpenClaw", &[]),
    ("Pi", &[]),
    ("Qoder", &["qodercli"]),
    ("Trae", &["traecli"]),
    ("ZCode", &[]),
];

/// 认识的统一写法；不认识的原样留下（只收一行、最多 40 字）。
pub(crate) fn name(raw: &str) -> Result<String, String> {
    let raw = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let squash = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let key = squash(&raw);
    if key.is_empty() || ["ai", "agent", "assistant"].contains(&key.as_str()) {
        return Err(vibec_lang::tr!(
            "说明文件缺少 by：写你所在的工具的名字，例如 \"by\":\"Claude Code\"、\"by\":\"Codex\"、\"by\":\"Google Antigravity\"。写工具名，不是模型名",
            "Description is missing by. Enter the tool you are running in (for example \"by\":\"Claude Code\", \"by\":\"Codex\", or \"by\":\"Google Antigravity\"), not the model name."
        ));
    }
    if let Some((n, _)) = KNOWN
        .iter()
        .find(|(n, other)| squash(n) == key || other.contains(&key.as_str()))
    {
        return Ok(n.to_string());
    }
    Ok(raw.chars().take(40).collect())
}

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn recognizes_codeg_aliases() {
        for raw in [
            "Codeg",
            "codeg",
            "codeg-cli",
            "codegcli",
            "codegapp",
            "Codeg App",
        ] {
            assert_eq!(name(raw).unwrap(), "Codeg", "input={raw}");
        }
    }
}
