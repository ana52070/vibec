//! 后台的中英文文案。界面选了什么语言，客户端和给 AI 用的 vbc 就说什么语言。
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

pub fn code() -> &'static str {
    if en() {
        "en"
    } else {
        "zh"
    }
}

/// 只认 zh 开头的是中文，其余一律英文。
pub fn set(code: &str) {
    EN.store(
        !code.trim().to_ascii_lowercase().starts_with("zh"),
        Ordering::Relaxed,
    );
}

/// 客户端和 vbc 是两个进程，靠这个目录里的文件说同一种语言。自动检查用 VIBEC_DATA_DIR 换地方，不碰真数据。
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("VIBEC_DATA_DIR") {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default();
    base.join("dev.vibec.client")
}

/// 启动时调用：环境变量 > 上次在界面里选的 > 系统语言。
pub fn init() {
    let picked = std::env::var("VIBEC_LANG")
        .ok()
        .or_else(|| std::fs::read_to_string(data_dir().join("lang")).ok());
    set(&picked
        .filter(|s| !s.trim().is_empty())
        .or_else(sys_locale::get_locale)
        .unwrap_or_else(|| "en".into()));
}

pub fn save(code: &str) -> std::io::Result<()> {
    set(code);
    std::fs::create_dir_all(data_dir())?;
    std::fs::write(data_dir().join("lang"), self::code())
}

/// `tr!("找不到 {path}", "{path} not found")`，两边用到的变量要一样。
#[macro_export]
macro_rules! tr {
    ($zh:literal, $en:literal $(, $($arg:tt)*)?) => {
        if $crate::en() { format!($en $(, $($arg)*)?) } else { format!($zh $(, $($arg)*)?) }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn follows_the_chosen_language() {
        let path = "a.cpp";
        super::set("zh-CN");
        assert_eq!(tr!("找不到 {path}", "{path} not found"), "找不到 a.cpp");
        super::set("en-US");
        assert_eq!(tr!("第 {} 行", "line {}", 3), "line 3");
        super::set("fr");
        assert_eq!(super::code(), "en");
    }
}
