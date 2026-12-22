//! 把一个工程的画布（和两个版本之间的审查结果）打成 JSON。界面检查用的数据由它生成，见 tests/data/make.py。
//! 用法：cargo run -p vibec-canvas --example dump -- <工程目录> [改之前的提交 改之后的提交]
use std::path::Path;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let repo = Path::new(args.first().ok_or("missing folder")?);
    let out = match &args[1..] {
        [base, head] => vibec_canvas::review(repo, base, head)?,
        _ => {
            let loaded = vibec_canvas::load(&vibec_canvas::Tree::Dir(repo.to_path_buf()))?;
            if let Some(p) = loaded.problems.first() {
                return Err(p.text.clone());
            }
            loaded.graph
        }
    };
    println!("{out}");
    Ok(())
}
