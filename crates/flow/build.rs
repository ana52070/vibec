use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// 仓库正式示例目录（主代理后续会把真实 greenhouse 示例放到这里）。
const SAMPLE_SOURCE_ROOT: &str = "../../examples/greenhouse";
/// 正式示例尚未就绪时使用的最小测试夹具目录。
const FALLBACK_SAMPLE_ROOT: &str = "tests/fixtures/sample";

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed={SAMPLE_SOURCE_ROOT}");
    println!("cargo:rerun-if-changed={SAMPLE_SOURCE_ROOT}/zh");
    println!("cargo:rerun-if-changed={SAMPLE_SOURCE_ROOT}/en");
    println!("cargo:rerun-if-changed={FALLBACK_SAMPLE_ROOT}");
    println!("cargo:rerun-if-changed={FALLBACK_SAMPLE_ROOT}/zh");
    println!("cargo:rerun-if-changed={FALLBACK_SAMPLE_ROOT}/en");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let mut code = String::new();

    for (const_name, lang) in [("SAMPLE_ZH", "zh"), ("SAMPLE_EN", "en")] {
        let primary = manifest_dir.join(SAMPLE_SOURCE_ROOT).join(lang);
        let fallback = manifest_dir.join(FALLBACK_SAMPLE_ROOT).join(lang);
        let chosen = if primary.join("issue.json").is_file() {
            Some(primary)
        } else if fallback.join("issue.json").is_file() {
            Some(fallback)
        } else {
            None
        };

        let mut files = Vec::new();
        if let Some(root) = chosen {
            collect_files(&root, &root, &mut files);
            files.sort_by(|a, b| a.0.cmp(&b.0));
        }

        code.push_str(&format!("pub const {const_name}: &[(&str, &[u8])] = &[\n"));
        for (rel, abs) in files {
            println!("cargo:rerun-if-changed={}", abs.display());
            let abs_str = abs.to_string_lossy();
            code.push_str(&format!("    ({rel:?}, include_bytes!({abs_str:?})),\n"));
        }
        code.push_str("];\n\n");
    }

    fs::write(out_dir.join("sample_bundle.rs"), code).expect("write sample_bundle.rs");
}

fn collect_files(root: &Path, cur: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(cur) else {
        return;
    };
    println!("cargo:rerun-if-changed={}", cur.display());
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files(root, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                let norm = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((norm, p));
            }
        }
    }
}
