use anyhow::{Context, Result};
use clap::Subcommand;
use serde::Deserialize;
use std::io::Read;
use vibec_core::ai;

#[derive(Subcommand)]
pub enum AiCmd {
    /// 读取公开配置（不返回 API Key）
    Config,
    /// 从标准输入读取 JSON 配置；key 为 null 或缺省时保留，空串清除
    Set,
    /// 测试已保存配置
    Test,
    /// 生成分支短述；省略 --title 时从标准输入读取 title/body JSON
    Slug {
        #[arg(long)]
        title: Option<String>,
        #[arg(long, default_value = "")]
        body: String,
    },
}
fn input<T: serde::de::DeserializeOwned>() -> Result<T> {
    let mut text = String::new();
    std::io::stdin()
        .take(1024 * 1024 + 1)
        .read_to_string(&mut text)
        .context("无法读取 AI 参数")?;
    anyhow::ensure!(text.len() <= 1024 * 1024, "AI 参数超过 1 MiB");
    serde_json::from_str(&text).map_err(|_| anyhow::anyhow!("AI 参数 JSON 格式无效"))
}
pub fn run(action: AiCmd) -> Result<()> {
    let value = match action {
        AiCmd::Config => serde_json::to_value(ai::load_public()?)?,
        AiCmd::Set => serde_json::to_value(ai::save(input()?)?)?,
        AiCmd::Test => {
            ai::test()?;
            serde_json::json!({"ok":true})
        }
        AiCmd::Slug { title, body } => {
            #[derive(Deserialize)]
            struct Issue {
                title: String,
                #[serde(default)]
                body: String,
            }
            let issue = match title {
                Some(title) => Issue { title, body },
                None => input()?,
            };
            serde_json::to_value(ai::suggest_slugs(&issue.title, &issue.body)?)?
        }
    };
    println!("{}", serde_json::to_string(&value)?);
    Ok(())
}
