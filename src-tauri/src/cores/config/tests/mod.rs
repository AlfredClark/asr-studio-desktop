//! 配置中心测试：共享导入 + 按主题拆分的子模块。

use super::cache::*;
use super::effects::*;
use super::keys::*;
use super::migrate::*;
use super::schema::*;
use super::store::*;
use super::types::*;
use super::*;
use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::cores::locale::Locale;

mod defaults_patch;
mod effects;
mod indicator_cache;
mod keys_serialization;
mod migration;
