//! ACP v1 协议辅助：initialize 参数、能力解析、选项统一化、认证错误识别与终端登录命令构造。

use crate::registry::LaunchSpec;
use crate::types::{AgentCan, TerminalCommand};
use serde_json::{json, Value};
use std::collections::HashMap;
use vibec_lang::tr;

pub const PROTOCOL_VERSION: u32 = 1;

/// 构造 ACP `initialize` 请求参数（严格遵循任务约定的能力声明）。
pub fn initialize_params() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientInfo": {
            "name": "vibec",
            "title": "Vibec",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "clientCapabilities": {
            "fs": {
                "readTextFile": false,
                "writeTextFile": false,
            },
            "terminal": false,
            "session": {
                "configOptions": {
                    "boolean": {}
                }
            },
            "elicitation": {
                "form": {},
                "url": {}
            },
            "auth": {
                "terminal": true
            }
        }
    })
}

/// Agent 在 `initialize` 响应里声明的能力摘要。
#[derive(Debug, Clone, Default)]
pub struct AgentCaps {
    pub supports_resume: bool,
    pub supports_load: bool,
    pub supports_fork: bool,
    pub supports_list: bool,
    pub supports_close: bool,
    pub auth_methods: Vec<Value>,
}

impl AgentCaps {
    pub fn from_initialize_result(result: &Value) -> Self {
        let caps = result.get("agentCapabilities");
        let sess_caps = caps.and_then(|c| {
            c.get("sessionCapabilities")
                .or_else(|| c.get("session_capabilities"))
        });

        let has_cap = |name: &str| {
            sess_caps
                .and_then(|s| s.get(name))
                .is_some_and(|v| !v.is_null())
        };

        let supports_resume = has_cap("resume");
        let supports_load = caps
            .and_then(|c| c.get("loadSession").or_else(|| c.get("load_session")))
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || has_cap("load");
        let supports_fork = has_cap("fork");
        let supports_list = has_cap("list");
        let supports_close = has_cap("close");

        let auth_methods = result
            .get("authMethods")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        Self {
            supports_resume,
            supports_load,
            supports_fork,
            supports_list,
            supports_close,
            auth_methods,
        }
    }

    /// 转换为对外暴露并持久化到 `caps.json` 的能力摘要。
    pub fn to_can(&self) -> AgentCan {
        AgentCan {
            fork: self.supports_fork,
            list: self.supports_list,
            load: self.supports_load,
            resume: self.supports_resume,
        }
    }
}

/// 会话选项状态：优先使用 `configOptions`，仅提供旧式 `modes`/`models` 时自动合成。
#[derive(Debug, Clone, Default)]
pub struct SessionOptionsState {
    pub options: Vec<Value>,
    pub has_native_config_options: bool,
    pub has_legacy_modes: bool,
    pub has_legacy_models: bool,
}

impl SessionOptionsState {
    pub fn from_session_response(result: &Value) -> Self {
        if let Some(arr) = result.get("configOptions").and_then(Value::as_array) {
            if !arr.is_empty() {
                // 有的 Agent 两种都给，而且说的不是一回事（DeepSeek 的“计划”只在旧式 modes 里）
                let extra = result
                    .get("modes")
                    .and_then(synthesize_mode_option)
                    .filter(|m| !covers_modes(arr, m));
                let has_legacy_modes = extra.is_some();
                return Self {
                    options: extra.into_iter().chain(arr.iter().cloned()).collect(),
                    has_native_config_options: true,
                    has_legacy_modes,
                    has_legacy_models: false,
                };
            }
        }

        let mut options = Vec::new();
        let mut has_legacy_modes = false;
        let mut has_legacy_models = false;

        if let Some(modes) = result.get("modes") {
            if let Some(opt) = synthesize_mode_option(modes) {
                options.push(opt);
                has_legacy_modes = true;
            }
        }
        if let Some(models) = result.get("models") {
            if let Some(opt) = synthesize_model_option(models) {
                options.push(opt);
                has_legacy_models = true;
            }
        }

        Self {
            options,
            has_native_config_options: false,
            has_legacy_modes,
            has_legacy_models,
        }
    }

    pub fn update_from_config_options(&mut self, arr: &[Value]) {
        let kept = self
            .options
            .iter()
            .find(|o| self.has_legacy_modes && is_option(o, "mode") && !covers_modes(arr, o))
            .cloned();
        self.has_legacy_modes = kept.is_some();
        self.options = kept.into_iter().chain(arr.iter().cloned()).collect();
        self.has_native_config_options = true;
    }

    pub fn apply_current_mode_update(&mut self, mode_id: &str) -> bool {
        for opt in &mut self.options {
            if is_mode_option(opt) && option_values(opt).contains(&mode_id) {
                if let Some(obj) = opt.as_object_mut() {
                    obj.insert(
                        "currentValue".to_string(),
                        Value::String(mode_id.to_string()),
                    );
                    return true;
                }
            }
        }
        false
    }

    pub fn apply_local_value(&mut self, option_id: &str, value: &Value) {
        for opt in &mut self.options {
            if opt.get("id").and_then(Value::as_str) == Some(option_id) {
                if let Some(obj) = opt.as_object_mut() {
                    obj.insert("currentValue".to_string(), value.clone());
                }
                return;
            }
        }
    }

    pub fn option_exists(&self, option_id: &str) -> bool {
        self.options
            .iter()
            .any(|o| o.get("id").and_then(Value::as_str) == Some(option_id))
    }

    pub fn option_is_boolean(&self, option_id: &str) -> bool {
        self.options
            .iter()
            .find(|o| o.get("id").and_then(Value::as_str) == Some(option_id))
            .and_then(|o| o.get("type"))
            .and_then(Value::as_str)
            == Some("boolean")
    }

    /// 查找当前 model 选项（`category=="model"` 或 `id=="model"`）中 `currentValue` 对应的展示名；
    /// 兼容平铺 options 与分组 `{ group / name, options: [...] }`。
    pub fn current_model_name(&self) -> String {
        let Some(opt) = self.options.iter().find(|o| is_model_option(o)) else {
            return String::new();
        };
        let Some(current) = opt
            .get("currentValue")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return String::new();
        };
        for item in opt
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(group_items) = item.get("options").and_then(Value::as_array) {
                for sub in group_items {
                    if sub.get("value").and_then(Value::as_str) == Some(current) {
                        return model_label(sub, current);
                    }
                }
            } else if item.get("value").and_then(Value::as_str) == Some(current) {
                return model_label(item, current);
            }
        }
        String::new()
    }
}

/// “Default (recommended)” 这种名字看不出是哪个模型，真名写在说明的第一段里。
fn model_label(item: &Value, current: &str) -> String {
    let text = |k: &str| item.get(k).and_then(Value::as_str).unwrap_or("").trim();
    let name = text("name");
    let real = text("description").split('·').next().unwrap_or("").trim();
    if name.to_ascii_lowercase().starts_with("default")
        && !real.is_empty()
        && real.chars().count() <= 40
    {
        return real.to_string();
    }
    if name.is_empty() { current } else { name }.to_string()
}

fn is_option(opt: &Value, id: &str) -> bool {
    opt.get("id").and_then(Value::as_str) == Some(id)
}

fn is_mode_option(opt: &Value) -> bool {
    is_option(opt, "mode") || opt.get("category").and_then(Value::as_str) == Some("mode")
}

fn is_model_option(opt: &Value) -> bool {
    opt.get("category").and_then(Value::as_str) == Some("model") || is_option(opt, "model")
}

/// 一个选项能选的所有值；分组的也摊平。
fn option_values(opt: &Value) -> Vec<&str> {
    let mut out = Vec::new();
    for item in opt
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match item.get("options").and_then(Value::as_array) {
            Some(group) => out.extend(group.iter().filter_map(|v| v.get("value")?.as_str())),
            None => out.extend(item.get("value").and_then(Value::as_str)),
        }
    }
    out
}

/// 新式选项里是不是已经有这套模式了。
fn covers_modes(arr: &[Value], modes: &Value) -> bool {
    let ids = option_values(modes);
    arr.iter().any(|o| {
        is_option(o, "mode")
            || (is_mode_option(o) && option_values(o).iter().any(|v| ids.contains(v)))
    })
}

fn synthesize_mode_option(modes: &Value) -> Option<Value> {
    let available = modes.get("availableModes")?.as_array()?;
    if available.is_empty() {
        return None;
    }
    let current = modes
        .get("currentModeId")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mapped: Vec<Value> = available
        .iter()
        .filter_map(|m| {
            let id = m.get("id")?.as_str()?;
            let name = m.get("name").and_then(Value::as_str).unwrap_or(id);
            let mut o = json!({ "value": id, "name": name });
            if let Some(desc) = m.get("description").and_then(Value::as_str) {
                o["description"] = Value::String(desc.to_string());
            }
            Some(o)
        })
        .collect();
    if mapped.is_empty() {
        return None;
    }
    Some(json!({
        "id": "mode",
        "name": tr!("模式", "Mode"),
        "category": "mode",
        "type": "select",
        "currentValue": current,
        "options": mapped,
    }))
}

fn synthesize_model_option(models: &Value) -> Option<Value> {
    let available = models.get("availableModels")?.as_array()?;
    if available.is_empty() {
        return None;
    }
    let current = models
        .get("currentModelId")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mapped: Vec<Value> = available
        .iter()
        .filter_map(|m| {
            let id = m.get("modelId")?.as_str()?;
            let name = m.get("name").and_then(Value::as_str).unwrap_or(id);
            let mut o = json!({ "value": id, "name": name });
            if let Some(desc) = m.get("description").and_then(Value::as_str) {
                o["description"] = Value::String(desc.to_string());
            }
            Some(o)
        })
        .collect();
    if mapped.is_empty() {
        return None;
    }
    Some(json!({
        "id": "model",
        "name": tr!("模型", "Model"),
        "category": "model",
        "type": "select",
        "currentValue": current,
        "options": mapped,
    }))
}

/// 判断 JSON-RPC error 是否属于“需要登录”。
pub fn is_auth_error(code: i64, message: &str) -> bool {
    if code == -32000 {
        return true;
    }
    let lower = message.to_ascii_lowercase();
    lower.contains("auth_required")
        || lower.contains("authentication required")
        || lower.contains("unauthenticated")
        || lower.contains("not authenticated")
        || lower.contains("login required")
        // DeepSeek 不走标准的登录流程，没配密钥时第一轮才报
        || lower.contains("no api key for")
        || lower.contains("missing_credential")
}

/// 把 JSON-RPC error 对象格式化成可读说明。
pub fn format_rpc_error(code: i64, message: &str, data: Option<&Value>) -> String {
    let base = if message.trim().is_empty() {
        tr!("错误码 {code}", "Error code {code}")
    } else {
        message.trim().to_string()
    };
    if let Some(d) = data.filter(|v| !v.is_null()) {
        let extra = match d {
            Value::String(s) => s.trim().to_string(),
            other => other.to_string(),
        };
        if !extra.is_empty() && !base.contains(&extra) && extra.len() <= 300 {
            return format!("{base}（{extra}）");
        }
    }
    base
}

/// 危险环境变量名（终端登录方法不允许静默覆盖）。
fn is_dangerous_login_env(upper_key: &str) -> bool {
    matches!(
        upper_key,
        "PATH"
            | "NODE_OPTIONS"
            | "PYTHONPATH"
            | "BASH_ENV"
            | "ENV"
            | "HTTPS_PROXY"
            | "HTTP_PROXY"
            | "ALL_PROXY"
            | "NO_PROXY"
            | "SSL_CERT_FILE"
            | "SSL_CERT_DIR"
            | "NODE_EXTRA_CA_CERTS"
            | "COMSPEC"
            | "PATHEXT"
    ) || upper_key.starts_with("LD_")
        || upper_key.starts_with("DYLD_")
}

/// 根据 `type: "terminal"` 的认证方式构造前端终端应启动的命令。
pub fn build_terminal_login_command(
    spec: &LaunchSpec,
    method: &Value,
) -> Result<TerminalCommand, String> {
    let mut args = spec.args.clone();
    if let Some(extra_args) = method.get("args").and_then(Value::as_array) {
        for item in extra_args {
            if let Some(s) = item.as_str() {
                args.push(s.to_string());
            }
        }
    }

    let mut env_map: HashMap<String, (String, String)> = HashMap::new();
    for (k, v) in &spec.env {
        env_map.insert(k.to_ascii_lowercase(), (k.clone(), v.clone()));
    }
    if let Some(extra_env) = method.get("env").and_then(Value::as_object) {
        for (k, v) in extra_env {
            let upper = k.to_ascii_uppercase();
            if is_dangerous_login_env(&upper) {
                continue;
            }
            if let Some(val_str) = v.as_str() {
                env_map.insert(k.to_ascii_lowercase(), (k.clone(), val_str.to_string()));
            }
        }
    }
    let mut env: Vec<(String, String)> = env_map.into_values().collect();
    env.sort_by(|a, b| a.0.cmp(&b.0));

    Ok(TerminalCommand {
        program: spec.program.clone(),
        args,
        env,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_model_shows_its_real_name() {
        let opt =
            |name: &str, desc: &str| json!({"value": "default", "name": name, "description": desc});
        for (name, desc, want) in [
            (
                "Default (recommended)",
                "Opus 5.6 · For complex work",
                "Opus 5.6",
            ),
            ("Default (recommended)", "", "Default (recommended)"),
            ("Gemini Neon", "Fast", "Gemini Neon"),
            ("", "", "default"),
        ] {
            assert_eq!(model_label(&opt(name, desc), "default"), want);
        }
    }

    fn value_of(st: &SessionOptionsState, id: &str) -> String {
        let opt = st.options.iter().find(|o| is_option(o, id)).unwrap();
        opt["currentValue"].as_str().unwrap().to_string()
    }

    // DeepSeek：文件权限在 configOptions 里，“计划”只在 modes 里，两个都要能选
    #[test]
    fn modes_beside_config_options_are_kept() {
        let sandbox = |now: &str| {
            json!({"id": "sandbox", "name": "文件权限", "category": "mode", "type": "select", "currentValue": now,
                   "options": [{"value": "read-only", "name": "只读"}, {"value": "workspace-write", "name": "可写工作区"}]})
        };
        let mut st = SessionOptionsState::from_session_response(&json!({
            "configOptions": [sandbox("workspace-write")],
            "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "常规"}, {"id": "plan", "name": "计划"}]},
        }));
        assert!(st.has_legacy_modes);
        assert!(st.apply_current_mode_update("plan"));
        st.update_from_config_options(&[sandbox("read-only")]);
        assert_eq!(st.options.len(), 2);
        assert_eq!(value_of(&st, "mode"), "plan");
        assert_eq!(value_of(&st, "sandbox"), "read-only");
    }

    // Claude Code：两边给的是同一套模式，只留新式的
    #[test]
    fn same_modes_are_not_shown_twice() {
        let st = SessionOptionsState::from_session_response(&json!({
            "configOptions": [{"id": "permission", "name": "Mode", "category": "mode", "type": "select", "currentValue": "default",
                               "options": [{"name": "组", "options": [{"value": "default", "name": "Default"}, {"value": "plan", "name": "Plan"}]}]}],
            "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Default"}, {"id": "plan", "name": "Plan"}]},
        }));
        assert_eq!(st.options.len(), 1);
        assert!(!st.has_legacy_modes);
    }

    #[test]
    fn missing_key_counts_as_sign_in() {
        assert!(is_auth_error(
            -32603,
            "Internal error: turn failed: llm-deepseek: no API key for provider route \"deepseek-official\""
        ));
        assert!(!is_auth_error(-32603, "Internal error: rate limited"));
    }

    #[test]
    fn parses_fork_list_close_caps() {
        let caps = AgentCaps::from_initialize_result(&json!({
            "agentCapabilities": {
                "loadSession": false,
                "sessionCapabilities": {
                    "fork": {},
                    "list": null,
                    "load": {},
                    "resume": {},
                    "close": {}
                }
            }
        }));
        assert!(caps.supports_fork);
        assert!(!caps.supports_list);
        assert!(caps.supports_load);
        assert!(caps.supports_resume);
        assert!(caps.supports_close);
        assert_eq!(
            caps.to_can(),
            AgentCan {
                fork: true,
                list: false,
                load: true,
                resume: true,
            }
        );
    }

    #[test]
    fn finds_current_model_name_flat_and_grouped() {
        let flat = SessionOptionsState::from_session_response(&json!({
            "configOptions": [{
                "id": "model",
                "type": "select",
                "currentValue": "big",
                "options": [
                    { "value": "small", "name": "Small" },
                    { "value": "big", "name": "Big Model" }
                ]
            }]
        }));
        assert_eq!(flat.current_model_name(), "Big Model");

        let grouped = SessionOptionsState::from_session_response(&json!({
            "configOptions": [{
                "id": "llm",
                "category": "model",
                "type": "select",
                "currentValue": "pro-2",
                "options": [
                    { "group": "Fast", "options": [{ "value": "lite", "name": "Lite" }] },
                    { "group": "Pro", "options": [{ "value": "pro-2", "name": "Pro 2.0" }] }
                ]
            }]
        }));
        assert_eq!(grouped.current_model_name(), "Pro 2.0");

        let missing = SessionOptionsState::from_session_response(&json!({
            "configOptions": [{
                "id": "model",
                "type": "select",
                "currentValue": "unknown",
                "options": [{ "value": "small", "name": "Small" }]
            }]
        }));
        assert_eq!(missing.current_model_name(), "");
    }
}
