use serde_json::json;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use vibec_plugins::{
    allowed_in, asset_in, inspect_in, install_in, list_in, parse_manifest, set_enabled_in,
    settings_get_in, settings_set_in, storage_get_in, storage_set_in, uninstall_in,
    validate_net_permission,
};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{ts}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_valid_plugin(dir: &Path, id: &str, version: &str, perms: &[&str], vibec: &str) {
    fs::create_dir_all(dir).unwrap();
    let manifest = json!({
        "id": id,
        "name": {"zh": "示例插件", "en": "Demo Plugin"},
        "description": {"zh": "测试用插件", "en": "Plugin for tests"},
        "version": version,
        "author": "tester",
        "vibec": vibec,
        "icon": "icon.svg",
        "main": "main.js",
        "unknownTopField": "should-be-ignored",
        "permissions": perms,
        "contributes": {
            "panels": [{"id": "panel1", "title": {"zh": "面板", "en": "Panel"}, "page": "panel.html", "where": "side"}],
            "commands": [{"id": "cmd1", "title": "Run", "key": "Ctrl+Alt+K"}],
            "settings": [
                {"id": "enabled", "title": "On", "type": "boolean", "default": true},
                {"id": "limit", "title": "Limit", "type": "number", "default": 10, "min": 1, "max": 50},
                {"id": "mode", "title": "Mode", "type": "select", "default": "fast", "options": [
                    {"value": "fast", "title": {"zh": "快", "en": "Fast"}},
                    {"value": "safe", "title": {"zh": "稳", "en": "Safe"}}
                ]}
            ],
            "themes": [{
                "id": "warm",
                "title": "Warm",
                "base": "light",
                "vars": {"bg": "#fbf6f2", "fg": "rgb(30, 30, 30)"},
                "code": {"comment": "rgba(100, 100, 100, 0.8)"}
            }]
        }
    });
    fs::write(
        dir.join("plugin.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    fs::write(dir.join("icon.svg"), "<svg></svg>").unwrap();
    fs::write(dir.join("main.js"), "console.log('ok');").unwrap();
    fs::write(dir.join("panel.html"), "<!doctype html><p>hi</p>").unwrap();
}

fn make_zip(path: &Path, entries: &[(&str, &[u8], Option<u32>)]) {
    let file = File::create(path).unwrap();
    let mut zw = zip::ZipWriter::new(file);
    for &(name, data, mode) in entries {
        let mut opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        if let Some(m) = mode {
            opts = opts.unix_permissions(m);
        }
        zw.start_file(name, opts).unwrap();
        zw.write_all(data).unwrap();
    }
    zw.finish().unwrap();
}

#[test]
fn manifest_rejects_bad_fields_and_validates_net_and_colors() {
    let base = |override_fn: fn(&mut serde_json::Value)| {
        let mut v = json!({
            "id": "acme.demo",
            "name": "Demo",
            "description": "Desc",
            "version": "1.0.0",
            "permissions": []
        });
        override_fn(&mut v);
        parse_manifest(&v.to_string())
    };

    assert!(base(|v| v["id"] = json!("NoDotId")).is_err());
    assert!(base(|v| v["id"] = json!("a.b.c")).is_err());
    assert!(base(|v| v["id"] = json!("Upper.case")).is_err());
    assert!(base(|v| v["version"] = json!("not-semver")).is_err());
    assert!(base(|v| v["permissions"] = json!(["unknown.perm"])).is_err());
    assert!(base(|v| v["icon"] = json!("../escape.svg")).is_err());
    assert!(base(|v| v["main"] = json!("C:/Windows/cmd.js")).is_err());
    assert!(base(|v| {
        v["contributes"] = json!({"themes": [{"id": "t", "title": "T", "base": "dark", "vars": {"a": "url(evil)"}}]});
    })
    .is_err());
    assert!(base(|v| {
        v["contributes"] = json!({"settings": [{"id": "s", "title": "S", "type": "number", "default": 99, "min": 1, "max": 10}]});
    })
    .is_err());

    // 网络权限白名单
    assert!(validate_net_permission("https://api.example.com").is_ok());
    assert!(validate_net_permission("https://api.example.com:8443").is_ok());
    assert!(validate_net_permission("http://localhost:3000").is_ok());
    assert!(validate_net_permission("http://127.0.0.1:8080").is_ok());
    assert!(validate_net_permission("http://localhost").is_err());
    assert!(validate_net_permission("http://api.example.com").is_err());
    assert!(validate_net_permission("https://*.example.com").is_err());
    assert!(validate_net_permission("https://api.example.com/path").is_err());
    assert!(validate_net_permission("https://user:pass@api.example.com").is_err());
}

#[test]
fn inspect_install_update_permissions_and_protocol_headers() {
    let data = unique_temp_dir("vibec-plugins-data");
    let src = unique_temp_dir("vibec-plugins-src");
    let v1_dir = src.join("v1");
    write_valid_plugin(
        &v1_dir,
        "acme.demo",
        "1.0.0",
        &["project.read", "net:https://api.example.com"],
        ">=1.0.0",
    );

    vibec_lang::set("zh");
    let preview = inspect_in(&v1_dir).unwrap();
    assert_eq!(preview.name, "示例插件");
    assert!(list_in(&data).is_empty(), "inspect 不应落盘");

    vibec_lang::set("en");
    let preview_en = inspect_in(&v1_dir).unwrap();
    assert_eq!(preview_en.name, "Demo Plugin");

    // 缺少授权时拒绝安装
    assert!(install_in(&data, &v1_dir, &["project.read".into()]).is_err());

    let installed = install_in(
        &data,
        &v1_dir,
        &["project.read".into(), "net:https://api.example.com".into()],
    )
    .unwrap();
    assert!(installed.enabled);
    assert!(allowed_in(&data, "acme.demo", "project.read"));
    assert!(!allowed_in(&data, "acme.demo", "terminal"));

    // 检查自定义协议响应与安全头
    let main_resp = asset_in(&data, "/acme.demo/__main__", "/*sdk*/", "/*css*/");
    assert_eq!(main_resp.status, 200);
    let body = String::from_utf8(main_resp.body.clone()).unwrap();
    assert!(body.contains("/_vibec/sdk.js"));
    assert!(body.contains("type=\"module\""));
    assert!(body.contains("/acme.demo/main.js"));
    fn header<'a>(resp: &'a vibec_plugins::AssetResponse, name: &str) -> &'a str {
        resp.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .unwrap()
    }
    let csp = header(&main_resp, "Content-Security-Policy");
    assert!(csp.contains("default-src 'none'"));
    assert!(csp.contains("connect-src https://api.example.com"));
    assert!(csp.contains("sandbox allow-scripts"));
    assert!(csp.contains("frame-src 'none'"));
    assert!(csp.contains("object-src 'none'"));
    assert_eq!(header(&main_resp, "X-Content-Type-Options"), "nosniff");
    assert_eq!(header(&main_resp, "Access-Control-Allow-Origin"), "*");
    assert_eq!(header(&main_resp, "Cache-Control"), "no-store");

    // 路径越界被拒绝
    assert_eq!(
        asset_in(&data, "/acme.demo/../plugins.json", "", "").status,
        404
    );

    // 存储与设置
    storage_set_in(&data, "acme.demo", "k1", json!({"n": 1})).unwrap();
    assert_eq!(
        storage_get_in(&data, "acme.demo", "k1").unwrap(),
        json!({"n": 1})
    );
    storage_set_in(&data, "acme.demo", "k1", json!(null)).unwrap();
    assert_eq!(
        storage_get_in(&data, "acme.demo", "k1").unwrap(),
        json!(null)
    );
    assert!(storage_set_in(&data, "acme.demo", "big", json!("x".repeat(1_050_000))).is_err());

    let defaults = settings_get_in(&data, "acme.demo").unwrap();
    assert_eq!(defaults["limit"], json!(10));
    assert!(settings_set_in(&data, "acme.demo", "limit", json!(99)).is_err());
    let updated = settings_set_in(&data, "acme.demo", "limit", json!(25)).unwrap();
    assert_eq!(updated["limit"], json!(25));

    // 同 id 更新新增权限：未同意则拒绝安装，旧版仍在
    let v2_dir = src.join("v2");
    write_valid_plugin(
        &v2_dir,
        "acme.demo",
        "1.1.0",
        &["project.read", "net:https://api.example.com", "terminal"],
        ">=1.0.0",
    );
    assert!(install_in(
        &data,
        &v2_dir,
        &["project.read".into(), "net:https://api.example.com".into()]
    )
    .is_err());
    assert_eq!(
        list_in(&data)[0].manifest.as_ref().unwrap().version,
        "1.0.0"
    );

    // 若磁盘清单直接被改成需要新权限，list 会标记 new_permissions 且禁用
    fs::copy(
        v2_dir.join("plugin.json"),
        data.join("plugins").join("acme.demo").join("plugin.json"),
    )
    .unwrap();
    let listed = list_in(&data);
    assert!(!listed[0].enabled);
    assert_eq!(listed[0].new_permissions, vec!["terminal"]);
    assert!(!allowed_in(&data, "acme.demo", "project.read"));
    assert_eq!(asset_in(&data, "/acme.demo/main.js", "", "").status, 403);

    // 禁用 & 卸载
    set_enabled_in(&data, "acme.demo", false).unwrap();
    uninstall_in(&data, "acme.demo").unwrap();
    assert!(list_in(&data).is_empty());
    assert!(!data.join("plugin-data").join("acme.demo.json").exists());

    let _ = fs::remove_dir_all(&data);
    let _ = fs::remove_dir_all(&src);
}

#[test]
fn zip_install_allows_wrapper_dir_and_blocks_slip_symlink_and_bomb() {
    let data = unique_temp_dir("vibec-zip-data");
    let src = unique_temp_dir("vibec-zip-src");

    // 1. 外面套一层目录的合法 zip 可以安装
    let good_manifest = json!({
        "id": "acme.zip",
        "name": "Zip Demo",
        "description": "ok",
        "version": "1.0.0",
        "vibec": ">=1.0.0",
        "permissions": []
    });
    let good_zip = src.join("good.zip");
    make_zip(
        &good_zip,
        &[(
            "outer-folder/plugin.json",
            good_manifest.to_string().as_bytes(),
            None,
        )],
    );
    let p = install_in(&data, &good_zip, &[]).unwrap();
    assert_eq!(p.id, "acme.zip");
    assert!(p.enabled);

    // 2. zip-slip
    let slip_zip = src.join("slip.zip");
    make_zip(&slip_zip, &[("../evil.txt", b"boom", None)]);
    assert!(install_in(&data, &slip_zip, &[]).is_err());

    // 3. Unix 符号链接条目（使用 add_symlink 写入真正的 S_IFLNK 属性）
    let sym_zip = src.join("sym.zip");
    {
        let file = File::create(&sym_zip).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        zw.start_file("plugin.json", SimpleFileOptions::default())
            .unwrap();
        zw.write_all(good_manifest.to_string().as_bytes()).unwrap();
        zw.add_symlink("link.js", "/etc/passwd", SimpleFileOptions::default())
            .unwrap();
        zw.finish().unwrap();
    }
    assert!(install_in(&data, &sym_zip, &[]).is_err());

    // 4. 压缩炸弹：单文件解压后超过 20 MB
    let bomb_zip = src.join("bomb.zip");
    let zeros = vec![0u8; 21 * 1024 * 1024];
    make_zip(
        &bomb_zip,
        &[
            ("plugin.json", good_manifest.to_string().as_bytes(), None),
            ("big.bin", &zeros, None),
        ],
    );
    assert!(install_in(&data, &bomb_zip, &[]).is_err());

    let _ = fs::remove_dir_all(&data);
    let _ = fs::remove_dir_all(&src);
}

#[test]
fn corrupted_plugins_json_backs_up_and_incompatible_or_broken_plugins_isolated() {
    let data = unique_temp_dir("vibec-corrupt-data");
    fs::create_dir_all(data.join("plugins").join("bad.plugin")).unwrap();
    fs::write(
        data.join("plugins").join("bad.plugin").join("plugin.json"),
        b"{broken",
    )
    .unwrap();

    let incompat_dir = data.join("plugins").join("old.plugin");
    write_valid_plugin(&incompat_dir, "old.plugin", "1.0.0", &[], ">=99.0.0");

    let good_dir = data.join("plugins").join("good.plugin");
    write_valid_plugin(&good_dir, "good.plugin", "1.0.0", &[], ">=1.0.0");

    // 写入损坏的 plugins.json
    fs::write(data.join("plugins.json"), b"not valid json!!!").unwrap();

    let items = list_in(&data);
    assert_eq!(items.len(), 3);
    let bad = items.iter().find(|p| p.id == "bad.plugin").unwrap();
    assert!(!bad.enabled && !bad.problem.is_empty());
    let old = items.iter().find(|p| p.id == "old.plugin").unwrap();
    assert!(!old.enabled && !old.problem.is_empty());
    let good = items.iter().find(|p| p.id == "good.plugin").unwrap();
    assert!(good.manifest.is_some());

    // 坏 plugins.json 已备份
    let has_backup = fs::read_dir(&data).unwrap().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with("plugins.json.broken.")
    });
    assert!(has_backup);

    let _ = fs::remove_dir_all(&data);
}
