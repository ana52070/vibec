//! 第三方插件管理库：清单校验、安装/更新/卸载、状态与存储、自定义协议资源服务。

mod install;
mod manifest;
mod protocol;
mod state;

pub use install::{
    allowed, allowed_in, inspect, inspect_in, install, install_in, list, list_in, set_enabled,
    set_enabled_in, uninstall, uninstall_in, Plugin,
};
pub use manifest::{
    parse_manifest, validate_manifest_dir, validate_net_permission, validate_permission,
    validate_plugin_id, Manifest, ResolvedCommand, ResolvedManifest, ResolvedPanel,
    ResolvedSetting, ResolvedSettingOption, ResolvedTheme,
};
pub use protocol::{asset, asset_in, AssetResponse, PLUGIN_ORIGIN};
pub use state::{
    plugins_dir, plugins_dir_in, settings_get, settings_get_in, settings_set, settings_set_in,
    storage_get, storage_get_in, storage_set, storage_set_in,
};
