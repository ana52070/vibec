use vibec_core::text::{decode, decode_as, encode, Enc};

#[test]
fn encoding_roundtrip_and_detection() {
    let text = "// 中文注释\r\nint main() { return 0; }\r\n";
    for enc in [Enc::Utf8, Enc::Utf8Bom, Enc::Gbk] {
        let bytes = encode(text, enc).unwrap();
        assert_eq!(decode(&bytes), (text.into(), enc));
        assert_eq!(decode_as(&bytes, enc), text);
        assert_eq!(encode(&decode(&bytes).0, enc).unwrap(), bytes);
    }
    assert_eq!(decode(b""), (String::new(), Enc::Utf8));
    assert_eq!(decode(b"abc").1, Enc::Utf8);
    assert_eq!(decode(&[0xef, 0xbb, 0xbf]).1, Enc::Utf8Bom);
}

#[test]
fn gbk_rejects_unrepresentable_characters() {
    let error = encode("中文😀", Enc::Gbk).unwrap_err().to_string();
    assert!(error.contains("UTF-8"));
    assert!(error.contains("无法"));
}

#[test]
fn encoding_wire_names() {
    for (enc, name) in [(Enc::Utf8, "utf-8"), (Enc::Utf8Bom, "utf-8-bom"), (Enc::Gbk, "gbk")] {
        assert_eq!(serde_json::to_string(&enc).unwrap(), format!("\"{name}\""));
        assert_eq!(serde_json::from_str::<Enc>(&format!("\"{name}\"")).unwrap(), enc);
    }
}

struct Fixture(std::path::PathBuf);
impl Fixture {
    fn new() -> Self {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!("vibec-enc-{}-{}", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn git(&self, args: &[&str]) {
        let out = std::process::Command::new("git").arg("-C").arg(&self.0).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }
}
impl Drop for Fixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

#[test]
fn file_io_preserves_encoding_and_rejects_conflicts_and_invalid_text() {
    use vibec_core::text::{read_file, write_file};
    let f = Fixture::new();
    let text = "// 中文\r\nint main() { return 0; }\r\n";
    let path = f.0.join("main.c");
    for enc in [Enc::Utf8, Enc::Utf8Bom, Enc::Gbk] {
        let bytes = encode(text, enc).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let meta = read_file(&f.0, "main.c", None).unwrap();
        assert_eq!((meta.text.as_str(), meta.encoding), (text, enc));
        write_file(&f.0, "main.c", &meta.text, enc, Some(meta.mtime)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(write_file(&f.0, "main.c", "changed", enc, Some(0)).unwrap_err().to_string().contains("CONFLICT"));
        assert!(write_file(&f.0, "main.c", "😀", Enc::Gbk, None).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    let forced = read_file(&f.0, "main.c", Some(Enc::Utf8)).unwrap();
    assert_eq!(forced.encoding, Enc::Utf8);
    assert_ne!(forced.text, text);
    assert!(read_file(&f.0, "../outside.c", None).is_err());
    assert!(write_file(&f.0, path.to_str().unwrap(), "", Enc::Utf8, None).is_err());
}

#[test]
fn gbk_project_blocks_and_git_versions_use_decoded_text() {
    let f = Fixture::new();
    f.git(&["init", "-q"]);
    let old = "int main() {\n  // 中文注释\n  const char *s = \"中文\";\n  return 0;\n}\n";
    let path = f.0.join("main.c");
    std::fs::write(&path, encode(old, Enc::Gbk).unwrap()).unwrap();
    let project = vibec_core::Project::open(&f.0).unwrap();
    let func = project.find("main").unwrap();
    assert!(project.source_of(func).unwrap().contains("中文注释"));
    assert!(!project.blocks(func).unwrap().is_empty());
    assert_eq!(vibec_core::git::file_line_changes(&f.0, "main.c").unwrap().added, vec![[1, 5]]);
    f.git(&["add", "main.c"]);
    f.git(&["-c", "user.name=编码测试", "-c", "user.email=enc@example.invalid", "commit", "-qm", "初始源码"]);
    let new = old.replace("return 0", "return 1");
    std::fs::write(&path, encode(&new, Enc::Gbk).unwrap()).unwrap();
    let changes = vibec_core::git::changes(&f.0, &project.config, "worktree").unwrap();
    assert_eq!(changes.functions.len(), 1);
    let change = &changes.functions[0];
    assert!(change.old.as_ref().unwrap().contains("中文注释"));
    assert!(change.new.as_ref().unwrap().contains("中文注释"));
    assert!(change.new.as_ref().unwrap().contains("return 1"));
    // 仅改变字节编码不改变函数语义。
    std::fs::write(&path, encode(old, Enc::Utf8).unwrap()).unwrap();
    assert!(vibec_core::git::changes(&f.0, &project.config, "worktree").unwrap().functions.is_empty());
}
