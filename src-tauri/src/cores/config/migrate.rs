//! 配置结构版本、迁移链与系统语言探测。

use serde_json::{Map, Value};

use super::keys::{KEY_LOCALE, KEY_SCHEMA_VERSION, STORE_FILE};
use super::schema::parse_schema_version;
use super::store::{lock_config, open_config_store, persist_diff};
use crate::cores::locale::Locale;

/// 当前配置结构版本：与应用大版本对齐，仅大版本发布时递增并在迁移链补对应步骤
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// 配置迁移步骤：把快照从 `MIGRATIONS` 的索引版本升到索引 + 1，就地修改。
/// 纯函数、不依赖 Tauri 运行时，可脱离 store 单测；未识别键原样保留。
pub(super) type Migration = fn(&mut Map<String, Value>);

/// 迁移链：索引即源版本号，长度必须等于 `CURRENT_SCHEMA_VERSION`
pub(super) const MIGRATIONS: &[Migration] = &[migrate_v0_to_v1];

/// v0 → v1：引入结构版本键，并把早期写坏的 `locale` 就地规整为合法标签，
/// 使磁盘值与运行时读取语义一致（读取侧本就经 `Locale::parse` 容错）
pub(super) fn migrate_v0_to_v1(map: &mut Map<String, Value>) {
    if let Some(raw) = map.get(KEY_LOCALE).and_then(Value::as_str) {
        map.insert(
            KEY_LOCALE.to_owned(),
            Value::from(Locale::parse(raw).as_str()),
        );
    }
}

/// 读取快照里的结构版本；缺失或脏值一律视为 `0`
pub(super) fn schema_version_of(map: &Map<String, Value>) -> u32 {
    parse_schema_version(map.get(KEY_SCHEMA_VERSION))
}

/// 把快照升到当前版本；返回是否需要写回磁盘
pub(super) fn migrate_snapshot(map: &mut Map<String, Value>) -> bool {
    if map.is_empty() {
        // 全新安装没有存量可迁移；首次真实写入自会带上版本号
        return false;
    }

    let from = schema_version_of(map);
    log::debug!("config schema v{from}, supported v{CURRENT_SCHEMA_VERSION}");
    if from > CURRENT_SCHEMA_VERSION {
        log::warn!(
            "config schema v{from} is newer than supported v{CURRENT_SCHEMA_VERSION}, leaving it untouched"
        );
        return false;
    }
    if from == CURRENT_SCHEMA_VERSION {
        return false;
    }

    for migration in MIGRATIONS.iter().skip(from as usize) {
        migration(map);
    }
    map.insert(
        KEY_SCHEMA_VERSION.to_owned(),
        Value::from(CURRENT_SCHEMA_VERSION),
    );
    true
}

/// 启动迁移：把磁盘上的配置升到当前结构版本（加锁入口）。
pub fn migrate(app: &tauri::AppHandle) {
    let _guard = lock_config();
    migrate_inner(app);
}

/// 启动迁移（无锁内部实现，调用方必须已持 `lock_config` 守卫）。
///
/// 首次落库会直接写上当前版本号，迁移必须跑在任何写入之前，否则旧盘再也升不上来。
/// `update` 内已幂等调用，此处供 `setup` 首行调用。
pub(super) fn migrate_inner(app: &tauri::AppHandle) {
    let store = match open_config_store(app) {
        Ok(store) => store,
        Err(err) => {
            log::warn!("failed to open {STORE_FILE}: {err:#}");
            return;
        }
    };

    let before: Map<String, Value> = store.entries().into_iter().collect();
    let mut after = before.clone();
    if !migrate_snapshot(&mut after) {
        return;
    }

    log::info!("migrating {STORE_FILE} to schema v{CURRENT_SCHEMA_VERSION}");
    if let Err(err) = persist_diff(&store, &before, &after) {
        log::warn!("failed to persist migrated config: {err:#}");
    }
}

/// 探测操作系统语言（BCP-47），失败或无法识别时回落默认语言
pub(super) fn detect_locale() -> Locale {
    tauri_plugin_os::locale().map_or_else(Locale::default, |raw| Locale::parse(&raw))
}
