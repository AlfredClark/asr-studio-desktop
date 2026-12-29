//! 配置键常量与落盘顺序清单。

/// 应用配置在 `tauri-plugin-store` 里的文件名（落在系统应用数据目录）
pub const STORE_FILE: &str = "config.json";
/// 配置结构版本在配置文件中的键名
pub(super) const KEY_SCHEMA_VERSION: &str = "schema_version";
/// 界面语言在配置文件中的键名
pub(super) const KEY_LOCALE: &str = "locale";
/// 识别语言在配置文件中的键名：`auto` 跟随音频，`chinese` 统一按中文解码
pub(super) const KEY_ASR_LANGUAGE: &str = "asr_language";
/// 服务模式在配置文件中的键名：`internal` 用应用内嵌识别器，`external` 调外部服务进程
pub(super) const KEY_SERVICE_MODE: &str = "service_mode";
/// 选中识别模型 id 在配置文件中的键名；空串表示未指定（按首个就绪模型解析）
pub(super) const KEY_SERVICE_SELECTED_MODEL: &str = "service_selected_model";
/// 选中录音设备 id 在配置文件中的键名；空串表示未指定（按系统默认/首个设备解析）
pub(super) const KEY_SERVICE_SELECTED_DEVICE: &str = "service_selected_device";
/// 外部服务程序路径在配置文件中的键名；空串表示未指定
pub(super) const KEY_SERVICE_SERVER_PATH: &str = "service_server_path";
/// 外部服务端口在配置文件中的键名；缺失或非法时回落默认端口
pub(super) const KEY_SERVICE_PORT: &str = "service_port";
/// 外部服务线程数在配置文件中的键名；`0` 表示跟随内部模式（可用核数减一）
pub(super) const KEY_SERVICE_THREADS: &str = "service_threads";
/// 外部服务推理后端在配置文件中的键名：`cpu` / `cuda` / `coreml`
pub(super) const KEY_SERVICE_PROVIDER: &str = "service_provider";
/// 开机自启在配置文件中的键名
pub(super) const KEY_AUTO_START: &str = "auto_start";
/// 记住窗口状态在配置文件中的键名
pub(super) const KEY_REMEMBER_WINDOW: &str = "remember_window";
/// 自动检查更新在配置文件中的键名
pub(super) const KEY_AUTO_CHECK_UPDATE: &str = "auto_check_update";
/// 录制/识别悬浮指示开关在配置文件中的键名；关闭时隐藏悬浮窗、托盘录制态与窗口内兜底
pub(super) const KEY_SHOW_RECORDING_INDICATOR: &str = "show_recording_indicator";
/// 悬浮指示位置在配置文件中的键名：`top` / `bottom`
pub(super) const KEY_INDICATOR_POSITION: &str = "indicator_position";
/// 悬浮指示间距（逻辑像素）在配置文件中的键名；范围 0..=256，默认 64
pub(super) const KEY_INDICATOR_MARGIN: &str = "indicator_margin";
/// 悬浮指示强调色在配置文件中的键名：`signal_red` / `amber` / `sky` / `emerald` / `violet`
pub(super) const KEY_INDICATOR_ACCENT: &str = "indicator_accent";
/// 悬浮指示背景不透明度（百分比）在配置文件中的键名；范围 25..=100，默认 75
pub(super) const KEY_INDICATOR_OPACITY: &str = "indicator_opacity";
/// 悬浮指示圆角形态在配置文件中的键名：`pill` / `rounded` / `square`
pub(super) const KEY_INDICATOR_SHAPE: &str = "indicator_shape";
/// 悬浮指示主题在配置文件中的键名：`dark` / `light` / `system`
pub(super) const KEY_INDICATOR_THEME: &str = "indicator_theme";
/// 悬浮指示描边开关在配置文件中的键名；默认开启
pub(super) const KEY_INDICATOR_BORDER: &str = "indicator_border";
/// 系统托盘开关在配置文件中的键名
pub(super) const KEY_TRAY_ENABLED: &str = "tray_enabled";
/// 关闭窗口行为在配置文件中的键名
pub(super) const KEY_CLOSE_BEHAVIOR: &str = "close_behavior";
/// 快速打开应用的全局快捷键在配置文件中的键名；空字符串表示禁用
pub(super) const KEY_SHORTCUT_QUICK_OPEN: &str = "shortcut_quick_open";
/// 语音识别的全局快捷键在配置文件中的键名；空字符串表示禁用
pub(super) const KEY_SHORTCUT_VOICE: &str = "shortcut_voice";
/// 快捷词库的全局快捷键在配置文件中的键名；空字符串表示禁用，仅服务运行时注册
pub(super) const KEY_SHORTCUT_QUICK_LEXICON: &str = "shortcut_quick_lexicon";
/// 指令触发的全局快捷键在配置文件中的键名；空字符串表示禁用，仅服务运行时注册
pub(super) const KEY_SHORTCUT_DIRECTIVE: &str = "shortcut_directive";
/// 快捷词库目标分组在配置文件中的键名；缺失或未知分组回落全局分组
pub(super) const KEY_QUICK_LEXICON_GROUP: &str = "quick_lexicon_group";
/// 快捷词库收录提醒开关在配置文件中的键名；控制是否通过浮窗显示收录结果
pub(super) const KEY_SHOW_QUICK_LEXICON_NOTICE: &str = "show_quick_lexicon_notice";
/// 快捷词库收录提醒时长（毫秒）在配置文件中的键名
pub(super) const KEY_QUICK_LEXICON_NOTICE_DURATION_MS: &str = "quick_lexicon_notice_duration_ms";
/// 指令执行提醒开关在配置文件中的键名；控制指令回放成功后是否通过浮窗显示提醒
pub(super) const KEY_SHOW_DIRECTIVE_NOTICE: &str = "show_directive_notice";
/// 快捷键语音识别结果的输出方式在配置文件中的键名
pub(super) const KEY_SHORTCUT_OUTPUT: &str = "shortcut_output";
/// 粘贴后是否恢复原剪贴板在配置文件中的键名；仅 `paste` 模式生效
pub(super) const KEY_SHORTCUT_PASTE_RESTORE: &str = "shortcut_paste_restore";
/// 模拟粘贴快捷键组合在配置文件中的键名；仅 `paste` 模式生效
pub(super) const KEY_SHORTCUT_PASTE_SHORTCUT: &str = "shortcut_paste_shortcut";
/// 各模型的用户指定目录在配置文件中的键名；值为 `{模型 id: 绝对路径}`，缺键或脏值回落空映射
pub(super) const KEY_CUSTOM_MODEL_DIRS: &str = "custom_model_dirs";
/// 词库生效分组在配置文件中的键名；值为分组 id 数组，缺失或脏值回落空数组（仅全局组生效）
pub(super) const KEY_ACTIVE_LEXICON_GROUPS: &str = "active_lexicon_groups";
/// 句末移除标点集在配置文件中的键名；空串表示不处理，写入时已去空格去重
pub(super) const KEY_STRIP_TRAILING_PUNCT: &str = "strip_trailing_punct";
/// 数字转换在配置文件中的键名；落盘标签见 `NumberConversion`，缺失或脏值回落不转换
pub(super) const KEY_NUMBER_CONVERSION: &str = "number_conversion";
/// 拼音纠正在配置文件中的键名；总开关，默认关闭
pub(super) const KEY_PINYIN_CORRECTION_ENABLED: &str = "pinyin_correction_enabled";
/// 拼音纠正选中规则在配置文件中的键名；值为规则 id 数组，脏 id 写入时过滤
pub(super) const KEY_PINYIN_CORRECTION_RULES: &str = "pinyin_correction_rules";
/// 拼音纠正是否应用于识别在配置文件中的键名；默认开启
pub(super) const KEY_PINYIN_CORRECTION_APPLY_RECOGNITION: &str =
    "pinyin_correction_apply_recognition";
/// 拼音纠正是否应用于指令在配置文件中的键名；默认开启
pub(super) const KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE: &str = "pinyin_correction_apply_directive";
/// 配置落盘的规范键顺序：按分类分组，未知键由序列化器按字母序追加到末尾。
/// 新增配置键必须同步此清单（单测校验与 `write_entries` 的写入集合一致）。
pub(super) const CONFIG_KEY_ORDER: &[&str] = &[
    // 元信息
    KEY_SCHEMA_VERSION,
    // 通用
    KEY_LOCALE,
    KEY_AUTO_START,
    KEY_REMEMBER_WINDOW,
    KEY_AUTO_CHECK_UPDATE,
    KEY_CLOSE_BEHAVIOR,
    // 托盘与悬浮指示
    KEY_TRAY_ENABLED,
    KEY_SHOW_RECORDING_INDICATOR,
    KEY_INDICATOR_POSITION,
    KEY_INDICATOR_MARGIN,
    KEY_INDICATOR_ACCENT,
    KEY_INDICATOR_OPACITY,
    KEY_INDICATOR_SHAPE,
    KEY_INDICATOR_THEME,
    KEY_INDICATOR_BORDER,
    // 快捷键
    KEY_SHORTCUT_QUICK_OPEN,
    KEY_SHORTCUT_VOICE,
    KEY_SHORTCUT_QUICK_LEXICON,
    KEY_SHORTCUT_DIRECTIVE,
    KEY_SHORTCUT_OUTPUT,
    KEY_SHORTCUT_PASTE_RESTORE,
    KEY_SHORTCUT_PASTE_SHORTCUT,
    // 词库与模型
    KEY_QUICK_LEXICON_GROUP,
    KEY_SHOW_QUICK_LEXICON_NOTICE,
    KEY_QUICK_LEXICON_NOTICE_DURATION_MS,
    KEY_SHOW_DIRECTIVE_NOTICE,
    KEY_ACTIVE_LEXICON_GROUPS,
    KEY_CUSTOM_MODEL_DIRS,
    // 识别与文本处理
    KEY_STRIP_TRAILING_PUNCT,
    KEY_NUMBER_CONVERSION,
    KEY_PINYIN_CORRECTION_ENABLED,
    KEY_PINYIN_CORRECTION_RULES,
    KEY_PINYIN_CORRECTION_APPLY_RECOGNITION,
    KEY_PINYIN_CORRECTION_APPLY_DIRECTIVE,
    KEY_ASR_LANGUAGE,
    // 服务
    KEY_SERVICE_MODE,
    KEY_SERVICE_SELECTED_MODEL,
    KEY_SERVICE_SELECTED_DEVICE,
    KEY_SERVICE_SERVER_PATH,
    KEY_SERVICE_PORT,
    KEY_SERVICE_THREADS,
    KEY_SERVICE_PROVIDER,
];
