//! 语音识别服务：sherpa-onnx 离线识别器的加载、启停与文件转写。
//!
//! 具体业务功能，故放在 `features`；可用 Tauri 运行时（模型目录定位），
//! 只能依赖 `cores` 的共享能力（模型清单与目录），`cores` 不得反向依赖本模块。
//! 识别器全局单例常驻内存（`SERVICE`），转写时取出独占使用后归还；
//! 快捷键触发的识别复用同一入口（`transcribe_file`），不经过命令层。

use crate::cores::config::{AsrLanguage, NumberConversion};
use crate::features::indicator::IndicatorRecognitionKind;
use crate::features::lexicon::TextSegment;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// 服务状态：启动中与运行中互斥，同一时刻只加载一个模型
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceState {
    /// 未加载任何模型
    Stopped,
    /// 正在加载模型（阻塞式加载，期间拒绝重复启动）
    Starting,
    /// 已加载，可接受转写
    Running,
}

/// 服务后端种类：状态快照用，前端据此渲染徽标
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ServiceBackendKind {
    /// 应用内嵌识别器
    Internal,
    /// 用户本机的外部服务进程
    External,
}

/// 服务状态快照：前端据此渲染徽标与按钮可用性
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ServiceStatus {
    /// 当前状态
    pub state: ServiceState,
    /// 已加载（或正在加载）的模型 id
    pub model_id: Option<String>,
    /// 已加载模型的展示名
    pub display_name: Option<String>,
    /// 模型加载耗时毫秒（仅运行中有效）
    pub load_ms: Option<u32>,
    /// 当前后端；停止态回落内部服务，仅展示用
    pub backend: ServiceBackendKind,
}

/// 文件转写结果：文本 + 音频时长 + 推理耗时 + 后处理替换片段，前端直接回显
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct TranscribeResult {
    /// 识别文本（空音频或静音时为空字符串，不算失败；已剥句末标点，与投递文本一致）
    pub text: String,
    /// 音频时长秒
    pub audio_sec: f64,
    /// 推理耗时毫秒
    pub infer_ms: u32,
    /// 词库替换展示片段：无替换时为空；数字转换追加同式片段（`Unchanged` 区内）
    pub segments: Vec<crate::features::lexicon::TextSegment>,
}

/// 服务后端：内嵌识别器常驻本进程内存，外部进程跑在本机回环上（句柄由
/// `cores::supervised_child` 单槽位托管，停止服务与退出进程两路都会查杀）
enum ServiceBackend {
    /// 应用内嵌 `sherpa-onnx` 识别器
    Internal {
        /// 独占使用时被取出，转写结束归还；`None` 且未忙表示正在加载
        recognizer: Option<sherpa_onnx::OfflineRecognizer>,
        /// `Qwen3-ASR` 的按 stream 语言约束（其他模型族为 `None`，由识别器配置承载）
        stream_language: Option<&'static str>,
    },
    /// 用户本机的 `sherpa-onnx-offline-websocket-server` 进程
    External {
        /// WebSocket 端点 URL（本机模式为 `ws://127.0.0.1:{port}`，预留远程服务入口）
        endpoint: String,
        /// 就绪前快照报 `Starting`，就绪后报 `Running`
        ready: bool,
    },
}

/// 服务单例：`None` 表示停止；内部模式转写时取出识别器独占使用后归还，
/// 外部模式转写时占忙位后经 `ws` 取回文本。
struct LoadedService {
    model_id: &'static str,
    display_name: &'static str,
    load_ms: u64,
    backend: ServiceBackend,
    /// 是否有转写正在占用解码位；内部模式为“取出未归还”，外部模式为“占位中”，
    /// 两种语义共用同一互斥，调用方提示口径一致
    busy: bool,
    /// 服务代际：每次 `start` 占位即领新号；停启交错时旧任务的归还/清理只认同代，
    /// 跨代写入一律丢弃（旧识别器不塞进新服务，新占位不被旧失败清掉）
    generation: u64,
}

/// `SenseVoice` 的语言码：自动跟随音频；强制中文时标准款用 `zh`、粤语增强款保留 `yue`
pub const fn sense_voice_language(
    spec: &crate::features::models::ModelSpec,
    language: AsrLanguage,
) -> &'static str {
    match (language, spec.sense_voice_cantonese) {
        (AsrLanguage::Auto, _) => "auto",
        (AsrLanguage::Chinese, true) => "yue",
        (AsrLanguage::Chinese, false) => "zh",
    }
}

/// `FunASR` Nano 的语言提示：拼进用户提示词“语音转写成{language}”；
/// 自动模式不指定语言，保持上游默认“语音转写：”
pub const fn funasr_nano_language(language: AsrLanguage) -> Option<&'static str> {
    match language {
        AsrLanguage::Auto => None,
        AsrLanguage::Chinese => Some("中文"),
    }
}

/// `Qwen3-ASR` 的语言约束：只能按 stream 设置，值是英文语言名（不是 `zh`）
const fn qwen3_stream_language(language: AsrLanguage) -> Option<&'static str> {
    match language {
        AsrLanguage::Auto => None,
        AsrLanguage::Chinese => Some("Chinese"),
    }
}

/// 按模型族取 stream 级语言：仅 `Qwen3-ASR` 需要，其余模型族由识别器配置承载
const fn stream_language_for(
    category: crate::features::models::ModelCategory,
    language: AsrLanguage,
) -> Option<&'static str> {
    match category {
        crate::features::models::ModelCategory::Qwen3Asr => qwen3_stream_language(language),
        crate::features::models::ModelCategory::FunasrNano
        | crate::features::models::ModelCategory::SenseVoice => None,
    }
}

/// 领新代际号；`wrapping` 防极端长运行回绕（回绕后仍靠“槽空 + 同代”双条件兜底）
fn next_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};

    static GENERATION: AtomicU64 = AtomicU64::new(0);
    GENERATION.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

/// 转写取消标志：`cancel_transcription` 置位，运行中的转写轮询到后提前结算；
/// 一次置位只消费一次（`take` 即清零），排队中的后来者不受牵连。
fn transcribe_cancel_flag() -> &'static AtomicBool {
    static CANCEL: OnceLock<AtomicBool> = OnceLock::new();
    CANCEL.get_or_init(|| AtomicBool::new(false))
}

/// 请求取消当前转写：幂等，无运行中转写时置位保留到下一次转写启动即消费
/// （调用方为取消命令与 `stop`，后者停服务同时中断等待中的转写结算）。
pub fn request_cancel_transcription() {
    transcribe_cancel_flag().store(true, Ordering::SeqCst);
}

/// 取走一次取消请求；返回真表示本次等待应提前结算
fn take_transcribe_cancel() -> bool {
    transcribe_cancel_flag().swap(false, Ordering::SeqCst)
}

/// 转写忙错误：与前端 `isTranscribeBusyFailure` 的同字面量会合，改名需两端同步
/// （`transcribe_busy_message_is_stable` 测试锁定取值）
pub const TRANSCRIBE_BUSY_MESSAGE: &str = "transcription already in progress";
/// 转写取消：前端取消按钮与 `stop` 联动的结算口径，改名需两端同步
pub const TRANSCRIBE_CANCELLED_MESSAGE: &str = "transcription cancelled";
/// 取消轮询步长：转写等待以此步长检查取消标志，200ms 内响应取消
const TRANSCRIBE_CANCEL_POLL_MS: u64 = 200;
/// 启动中错误：服务占位加载时转写直接拒绝，不与“忙”混淆
pub const SERVICE_STARTING_MESSAGE: &str = "service is starting, please wait";
/// 识别器加载超时秒：2GB 级大模型慢盘加载兜底，超时清占位并分离回收后台句柄
const LOAD_TIMEOUT_SECS: u64 = 900;
/// 单次转写超时秒：onnx 解码不可中断，超时后分离等待其结束再归还，服务保持可用
const TRANSCRIBE_TIMEOUT_SECS: u64 = 900;

/// 转写排队等待秒：前序转写未归还时后来者排队而非直接报忙，超限才报忙
const QUEUE_WAIT_SECS: u64 = 60;

/// 超时常量编译期断言：0 会让 `timeout` 立刻超时，服务永远不可用
const _: () = {
    assert!(LOAD_TIMEOUT_SECS > 0);
    assert!(TRANSCRIBE_TIMEOUT_SECS > 0);
    assert!(QUEUE_WAIT_SECS > 0);
};

fn service_lock() -> &'static Mutex<Option<LoadedService>> {
    static SERVICE: OnceLock<Mutex<Option<LoadedService>>> = OnceLock::new();
    SERVICE.get_or_init(|| Mutex::new(None))
}

fn lock_service() -> std::sync::MutexGuard<'static, Option<LoadedService>> {
    service_lock().lock().unwrap_or_else(|poison| {
        log::error!("asr service lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 查询服务状态快照；纯内存读，不碰模型
pub fn status() -> ServiceStatus {
    // 锁只在快照块内持有：字段全部转自有后再组装，不带锁返回
    let current = {
        let guard = lock_service();
        guard.as_ref().map(|service| {
            let backend = match &service.backend {
                ServiceBackend::Internal { .. } => ServiceBackendKind::Internal,
                ServiceBackend::External { .. } => ServiceBackendKind::External,
            };
            (
                is_backend_ready(&service.backend),
                backend,
                service.model_id.to_owned(),
                service.display_name.to_owned(),
                u32::try_from(service.load_ms).unwrap_or(u32::MAX),
            )
        })
    };
    match current {
        None => ServiceStatus {
            state: ServiceState::Stopped,
            model_id: None,
            display_name: None,
            load_ms: None,
            backend: ServiceBackendKind::Internal,
        },
        Some((running, backend, model_id, display_name, load_ms)) => ServiceStatus {
            state: if running {
                ServiceState::Running
            } else {
                ServiceState::Starting
            },
            model_id: Some(model_id),
            display_name: Some(display_name),
            load_ms: running.then_some(load_ms),
            backend,
        },
    }
}

/// 启动服务：按配置的服务模式分发；内部模式走内嵌识别器，外部模式拉起本机服务进程。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn start(app: &tauri::AppHandle, model_id: &str) -> anyhow::Result<()> {
    if crate::cores::config::load_service_mode(app) == crate::cores::config::ServiceMode::External {
        return start_external(app, model_id).await;
    }
    start_internal(app, model_id).await
}

/// 外部模式启动：校验程序路径与模型就绪，拉起服务进程并等到就绪；
///
/// 占位与代际语义与内部模式一致：并发启动互斥，失败清占位；成功后注册语音快捷键。
/// （仅桌面端）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn start_external(app: &tauri::AppHandle, model_id: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    use tauri::Manager;

    let spec = crate::features::models::find_spec(model_id).context("unknown model id")?;
    let language = crate::cores::config::load_asr_language(app);
    let program = crate::cores::config::load_service_server_path(app);
    crate::features::external::validate_program(&program)?;
    let port = crate::cores::config::load_service_port(app);
    let endpoint = crate::features::external::local_endpoint(port);
    let threads =
        crate::features::external::resolve_threads(crate::cores::config::load_service_threads(app));
    let provider = crate::cores::config::load_service_provider(app);
    let generation = next_generation();
    {
        // 单守卫内检查并占位：两路并发 `start` 不会同时通过检查（TOCTOU 已堵）
        let mut guard = lock_service();
        if guard.is_some() {
            anyhow::bail!("service is already running or starting");
        }
        *guard = Some(LoadedService {
            model_id: spec.id,
            display_name: spec.display_name,
            load_ms: 0,
            backend: ServiceBackend::External {
                endpoint: endpoint.clone(),
                ready: false,
            },
            busy: false,
            generation,
        });
    }
    crate::cores::tray::refresh_menu(app);
    let report = match crate::features::models::verify_model(app, spec.id) {
        Ok(report) => report,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    if report.status != crate::features::models::ModelStatus::Ready {
        clear_placeholder_and_refresh(app, generation);
        anyhow::bail!("model is not ready, download and verify it first");
    }
    let dir = match crate::features::models::resolve_model_dir(app, spec) {
        Ok(dir) => dir,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let log_path = match app
        .path()
        .app_data_dir()
        .context("failed to resolve app data dir")
    {
        Ok(path) => path.join(crate::features::external::SERVER_LOG_FILE_NAME),
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let args = crate::features::external::build_server_args(
        spec, &dir, language, threads, provider, port, &log_path,
    );
    let started = std::time::Instant::now();
    if let Err(err) =
        crate::features::external::spawn_and_wait_ready(&program, &args, port, &endpoint, &log_path)
            .await
    {
        clear_placeholder_and_refresh(app, generation);
        return Err(err);
    }
    let load_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut guard = lock_service();
    // 只认同代占位：期间被停止重起（新代际）则丢弃，不覆盖新服务
    if let Some(service) = guard.as_mut()
        && service.generation == generation
    {
        service.load_ms = load_ms;
        if let ServiceBackend::External { ready, .. } = &mut service.backend {
            *ready = true;
        }
    }
    drop(guard);
    // 启动成功才开始监听语音、快捷词库与指令快捷键：注册存量组合，失败只记日志，
    // 前端在启动结算后经 `is_shortcut_registered` 自行提示换组合
    crate::cores::shortcut::set_voice_active(app, true);
    crate::cores::shortcut::set_quick_lexicon_active(app, true);
    crate::cores::shortcut::set_directive_active(app, true);
    crate::features::indicator::on_service_started(app);
    crate::cores::tray::refresh_menu(app);
    Ok(())
}

/// 内部模式启动：先校验模型就绪（未下载或不完整直接拒绝），再阻塞加载；
///
/// 同一时刻只允许一个服务：运行中或启动中重复调用直接报错，
/// 换模型由调用方先停再启（前端自动串行）。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn start_internal(app: &tauri::AppHandle, model_id: &str) -> anyhow::Result<()> {
    use anyhow::Context;

    let spec = crate::features::models::find_spec(model_id).context("unknown model id")?;
    // 语言在加载时定格：SenseVoice / FunASR Nano 写进识别器配置，Qwen3 存到服务实例；
    // 运行中改配置需重启服务才生效（前端据此走停旧启新）
    let language = crate::cores::config::load_asr_language(app);
    let generation = next_generation();
    {
        // 单守卫内检查并占位：两路并发 `start` 不会同时通过检查（TOCTOU 已堵）
        let mut guard = lock_service();
        if guard.is_some() {
            anyhow::bail!("service is already running or starting");
        }
        *guard = Some(LoadedService {
            model_id: spec.id,
            display_name: spec.display_name,
            load_ms: 0,
            backend: ServiceBackend::Internal {
                recognizer: None,
                stream_language: stream_language_for(spec.category, language),
            },
            busy: false,
            generation,
        });
    }
    crate::cores::tray::refresh_menu(app);
    let report = match crate::features::models::verify_model(app, spec.id) {
        Ok(report) => report,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    if report.status != crate::features::models::ModelStatus::Ready {
        clear_placeholder_and_refresh(app, generation);
        anyhow::bail!("model is not ready, download and verify it first");
    }

    let dir = match crate::features::models::resolve_model_dir(app, spec) {
        Ok(dir) => dir,
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let config = build_recognizer_config(spec, &dir, language);
    let started = std::time::Instant::now();
    let mut load_task =
        tokio::task::spawn_blocking(move || sherpa_onnx::OfflineRecognizer::create(&config));
    let load_outcome = if let Ok(join) = tokio::time::timeout(
        std::time::Duration::from_secs(LOAD_TIMEOUT_SECS),
        &mut load_task,
    )
    .await
    {
        match join {
            Ok(result) => result.context("failed to create recognizer"),
            Err(err) => {
                clear_placeholder_and_refresh(app, generation);
                return Err(err).context("recognizer load task failed");
            }
        }
    } else {
        // 超时不抛弃后台线程：分离等待其结束再丢弃句柄，避免阻塞线程泄漏识别器内存
        tokio::spawn(async move {
            let _ = load_task.await;
        });
        clear_placeholder_and_refresh(app, generation);
        anyhow::bail!("recognizer load timed out after {LOAD_TIMEOUT_SECS}s");
    };
    let recognizer = match load_outcome {
        Ok(recognizer) => recognizer,
        // 加载失败清占位：否则快照永远停在 `Starting`，前端切模型与启动按钮持续被禁
        Err(err) => {
            clear_placeholder_and_refresh(app, generation);
            return Err(err);
        }
    };
    let load_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let mut guard = lock_service();
    // 只认同代占位：期间被停止重起（新代际）则丢弃本次句柄，不覆盖新服务
    if let Some(service) = guard.as_mut()
        && service.generation == generation
    {
        service.load_ms = load_ms;
        if let ServiceBackend::Internal {
            recognizer: slot, ..
        } = &mut service.backend
        {
            *slot = Some(recognizer);
        }
    }
    drop(guard);
    // 启动成功才开始监听语音、快捷词库与指令快捷键：注册存量组合，失败只记日志，
    // 前端在启动结算后经 `is_shortcut_registered` 自行提示换组合
    crate::cores::shortcut::set_voice_active(app, true);
    crate::cores::shortcut::set_quick_lexicon_active(app, true);
    crate::cores::shortcut::set_directive_active(app, true);
    crate::features::indicator::on_service_started(app);
    crate::cores::tray::refresh_menu(app);
    Ok(())
}

/// 启动服务；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn start(_app: &tauri::AppHandle, _model_id: &str) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("asr service is not supported on mobile"))
}

/// 停止服务：释放识别器占用的内存（内部模式）或查杀外部服务进程，并解绑语音、
/// 快捷词库与指令快捷键；未运行视为成功（幂等）
///
/// 同时置位转写取消：等待中的转写提前以取消结算，不再空等解码完成
pub fn stop(app: &tauri::AppHandle) {
    request_cancel_transcription();
    crate::cores::supervised_child::kill_child();
    *lock_service() = None;
    crate::cores::shortcut::set_voice_active(app, false);
    crate::cores::shortcut::set_quick_lexicon_active(app, false);
    crate::cores::shortcut::set_directive_active(app, false);
    crate::features::indicator::on_service_stopped();
    crate::cores::tray::refresh_menu(app);
}

/// 按服务运行态对账语音快捷键注册：配置更新（改键 / 清空 / 重置）后由命令层调用，
/// 运行中保证存量组合已注册，停止态保证不占用全局按键；注册失败只记日志
pub fn sync_voice_shortcut(app: &tauri::AppHandle) {
    crate::cores::shortcut::set_voice_active(app, lock_service().is_some());
}

/// 按服务运行态对账快捷词库快捷键注册：与语音路同生命周期，调用点与之保持一致
pub fn sync_quick_lexicon_shortcut(app: &tauri::AppHandle) {
    crate::cores::shortcut::set_quick_lexicon_active(app, lock_service().is_some());
}

/// 按服务运行态对账指令快捷键注册：与语音路同生命周期，调用点与之保持一致
pub fn sync_directive_shortcut(app: &tauri::AppHandle) {
    crate::cores::shortcut::set_directive_active(app, lock_service().is_some());
}

/// 按分类组装识别器配置：文件路径全部派生自模型目录，不手写绝对路径；
///
/// `SenseVoice` 的模型文件与逆文本正则化按 `ModelSpec` 取值（int8/全精度与标点支持因包而异）。
/// `SenseVoice` / `FunASR` Nano 的语言在加载时定格（Qwen3 走按 stream 约束，见 `transcribe_blocking`）。
/// qwen3 的生成长度取 256（默认 128 会截断长音频，1024 则短音频拖尾时跑满约 7 秒）：
/// 覆盖约 30 秒中文语音，超长音频会被截断（已知取舍，与外部服务一致）。
fn build_recognizer_config(
    spec: &'static crate::features::models::ModelSpec,
    dir: &std::path::Path,
    language: AsrLanguage,
) -> sherpa_onnx::OfflineRecognizerConfig {
    use sherpa_onnx::{
        OfflineFunASRNanoModelConfig, OfflineQwen3ASRModelConfig, OfflineRecognizerConfig,
        OfflineSenseVoiceModelConfig,
    };

    let file = |name: &str| Some(dir.join(name).to_string_lossy().into_owned());
    let mut config = OfflineRecognizerConfig::default();
    config.model_config.num_threads = num_cpus();
    config.model_config.debug = false;
    config.decoding_method = Some("greedy_search".to_string());
    match spec.category {
        crate::features::models::ModelCategory::FunasrNano => {
            config.model_config.funasr_nano = OfflineFunASRNanoModelConfig {
                encoder_adaptor: file(spec.funasr_encoder_adaptor),
                embedding: file(spec.funasr_embedding),
                llm: file(spec.funasr_llm),
                tokenizer: file("Qwen3-0.6B"),
                // Rust binding 的默认值是 0/1.0/1.0/0，与 C++ 侧默认不一致：
                // 不显式写死会变成随机采样，输出容易跑偏、语言漂移
                max_new_tokens: 512,
                temperature: 1e-6,
                top_p: 0.8,
                seed: 42,
                language: funasr_nano_language(language).map(str::to_owned),
                itn: 1,
                ..Default::default()
            };
        }
        crate::features::models::ModelCategory::Qwen3Asr => {
            config.model_config.qwen3_asr = OfflineQwen3ASRModelConfig {
                conv_frontend: file("conv_frontend.onnx"),
                encoder: file("encoder.int8.onnx"),
                decoder: file("decoder.int8.onnx"),
                tokenizer: file("tokenizer"),
                max_total_len: 8192,
                max_new_tokens: 256,
                ..Default::default()
            };
        }
        crate::features::models::ModelCategory::SenseVoice => {
            config.model_config.sense_voice = OfflineSenseVoiceModelConfig {
                model: file(spec.model_file),
                language: Some(sense_voice_language(spec, language).to_owned()),
                use_itn: spec.use_itn,
            };
            config.model_config.tokens = file("tokens.txt");
        }
    }
    config
}

/// 推理线程数：全核减一，给录音回调与界面留一个核；单核机回落 1
pub fn num_cpus() -> i32 {
    std::thread::available_parallelism()
        .ok()
        .and_then(|count| i32::try_from(count.get()).ok())
        .filter(|count| *count > 0)
        .map_or(1, |count| count.saturating_sub(1).max(1))
}

/// 转写排队锁：并发转写按 FIFO 串行而非直接报忙；`take/put` 仍在临界区内执行，
/// 停止服务不经此锁（`stop` 直接清空槽位，排队者随后取到“未运行”）
fn transcribe_queue_lock() -> &'static tokio::sync::Mutex<()> {
    static QUEUE: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    QUEUE.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// 解码位：内部模式独占识别器句柄，外部模式占忙位后经 `ws` 取文本；
///
/// 调用方负责按代归还（内部 `put_back_recognizer`、外部 `clear_busy`），
/// 超时分离回收同样按代处理。
enum DecodeSlot {
    /// 内嵌识别器独占使用权，连同代际号与 `stream` 语言约束一起交调用方
    Internal {
        generation: u64,
        recognizer: sherpa_onnx::OfflineRecognizer,
        stream_language: Option<&'static str>,
    },
    /// 外部服务占位，连同代际号与 WebSocket 端点一起交调用方
    External { generation: u64, endpoint: String },
}

/// 取出解码位：服务未运行、启动中、已有转写占用三种情况错误各异，
///
/// 与旧 `take_recognizer` 同口径（忙、启动中、未运行三态），前端提示不变
fn take_decode_slot() -> anyhow::Result<DecodeSlot> {
    let mut guard = lock_service();
    let slot = match guard.as_mut() {
        None => anyhow::bail!("service is not running"),
        Some(service) => match &mut service.backend {
            ServiceBackend::Internal {
                recognizer,
                stream_language,
            } => {
                if let Some(taken) = recognizer.take() {
                    service.busy = true;
                    DecodeSlot::Internal {
                        generation: service.generation,
                        recognizer: taken,
                        stream_language: *stream_language,
                    }
                } else {
                    if service.busy {
                        anyhow::bail!(TRANSCRIBE_BUSY_MESSAGE);
                    }
                    anyhow::bail!(SERVICE_STARTING_MESSAGE);
                }
            }
            ServiceBackend::External { endpoint, ready } => {
                if !*ready {
                    anyhow::bail!(SERVICE_STARTING_MESSAGE);
                }
                if service.busy {
                    anyhow::bail!(TRANSCRIBE_BUSY_MESSAGE);
                }
                service.busy = true;
                DecodeSlot::External {
                    generation: service.generation,
                    endpoint: endpoint.clone(),
                }
            }
        },
    };
    drop(guard);
    Ok(slot)
}

/// 归还识别器：只认同代且槽空；期间被停止（无槽）或换新（新代际）则直接释放旧句柄，
/// 不覆盖新状态；归还必清 `busy`，超时分离回收走同一入口
fn put_back_recognizer(generation: u64, recognizer: sherpa_onnx::OfflineRecognizer) {
    if let Some(service) = lock_service().as_mut()
        && service.generation == generation
    {
        service.busy = false;
        if let ServiceBackend::Internal {
            recognizer: slot, ..
        } = &mut service.backend
        {
            slot.get_or_insert(recognizer);
        }
    }
}

/// 仅清 `busy`：阻塞任务异常结束（panic/取消）导致识别器丢失时调用，
/// 只认同代，避免把新服务的忙态误清；新服务本就没有旧 `busy`，天然安全
fn clear_busy(generation: u64) {
    if let Some(service) = lock_service().as_mut()
        && service.generation == generation
    {
        service.busy = false;
    }
}

/// 后端是否已就绪（运行中）：内部看识别器是否就位，外部看 `ready` 标记
const fn is_backend_ready(backend: &ServiceBackend) -> bool {
    match backend {
        ServiceBackend::Internal { recognizer, .. } => recognizer.is_some(),
        ServiceBackend::External { ready, .. } => *ready,
    }
}

/// 清启动占位：只认“同代且仍为空槽”（加载中）；停启交错产生的新占位不受旧失败牵连
fn clear_placeholder(generation: u64) {
    let mut guard = lock_service();
    let is_mine = guard.as_ref().is_some_and(|service| {
        service.generation == generation && !is_backend_ready(&service.backend)
    });
    if is_mine {
        *guard = None;
    }
}

/// 启动失败收尾：清占位并刷新托盘菜单，避免菜单停在“正在启动…”
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn clear_placeholder_and_refresh(app: &tauri::AppHandle, generation: u64) {
    clear_placeholder(generation);
    crate::cores::tray::refresh_menu(app);
}

/// 排队/转写超时的错误口径：停止态报“未运行”，运行态才报忙，避免误导等待
fn busy_or_stopped_error() -> anyhow::Error {
    if lock_service().is_none() {
        anyhow::anyhow!("service is not running")
    } else {
        anyhow::anyhow!(TRANSCRIBE_BUSY_MESSAGE)
    }
}

/// 去掉 Windows 规范化路径的 `\\?\` 前缀（含 `\\?\UNC\` 网络路径）；无前缀原样返回。
/// `within_dir_windows` 与非 Windows 的 `is_within_dir` 共用。纯函数，可单测。
fn strip_verbatim_prefix_str(text: &str) -> String {
    text.strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| text.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| text.to_owned())
}

/// Windows 归属判定：统一分隔符、去 `\\?\` 前缀后忽略大小写比较，
/// 保证 `C:\AppData` 不匹配 `C:\AppDataEvil\a.wav`。
/// 用字符串比较而非 `Component`，Linux 单测也能覆盖 Windows 分支。纯函数，可单测。
#[cfg_attr(not(windows), allow(dead_code))]
fn within_dir_windows(file: &std::path::Path, root: &std::path::Path) -> bool {
    fn normalize(text: &str) -> String {
        let unified = text.replace('/', "\\");
        let stripped = strip_verbatim_prefix_str(&unified);
        stripped.trim_end_matches('\\').to_lowercase()
    }
    let file = normalize(&file.to_string_lossy());
    let root = normalize(&root.to_string_lossy());
    if root.is_empty() {
        return false;
    }
    file == root || file.starts_with(&format!("{root}\\"))
}

/// 路径归属判定：两侧须已规范化；Windows 去前缀并忽略大小写，
/// 其他平台直接按组件比较。纯函数，可单测。
fn is_within_dir(file: &std::path::Path, root: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        within_dir_windows(file, root)
    }
    #[cfg(not(windows))]
    {
        let file = std::path::PathBuf::from(strip_verbatim_prefix_str(&file.to_string_lossy()));
        let root = std::path::PathBuf::from(strip_verbatim_prefix_str(&root.to_string_lossy()));
        file.starts_with(root)
    }
}

/// 转写音频文件（词库后处理版）：服务必须运行中；路径收敛到应用数据目录内，目录外拒绝；
///
/// 识别器取出独占使用后归还；归还时服务已被停止则直接释放。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn transcribe_file(
    app: &tauri::AppHandle,
    path: &str,
) -> anyhow::Result<TranscribeResult> {
    transcribe_file_inner(app, path, true, IndicatorRecognitionKind::Text).await
}

/// 转写音频文件（原始文本版，供指令触发匹配用）：除跳过词库后处理外与常规转写一致
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn transcribe_file_raw(
    app: &tauri::AppHandle,
    path: &str,
) -> anyhow::Result<TranscribeResult> {
    transcribe_file_inner(app, path, false, IndicatorRecognitionKind::Directive).await
}

/// 转写音频文件：服务必须运行中；路径收敛到应用数据目录内，目录外拒绝；
///
/// 识别器取出独占使用后归还；归还时服务已被停止则直接释放。
/// （仅桌面端，移动端直接报错）
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn transcribe_file_inner(
    app: &tauri::AppHandle,
    path: &str,
    post_process: bool,
    recognition_kind: IndicatorRecognitionKind,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;
    use tauri::Manager;

    let root = app
        .path()
        .app_data_dir()
        .context("failed to resolve app data dir")?;
    let canonical = std::path::Path::new(path)
        .canonicalize()
        .context("audio file not found")?;
    // 两侧都规范化后再比较：Windows 的 `canonicalize` 给文件加 `\\?\` 前缀，
    // 根目录不规范化会误判为目录外（录制后立刻转写也被拒绝即此因）
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.clone());
    if !is_within_dir(&canonical, &canonical_root) {
        log::warn!(
            "reject transcribe outside app data: file={} root={}",
            canonical.display(),
            canonical_root.display()
        );
        anyhow::bail!("audio file is outside app data dir");
    }
    // 路径校验先行：目录外请求不占排队位；排队超限按实际状态报忙/未运行
    let _queue_guard = tokio::time::timeout(
        std::time::Duration::from_secs(QUEUE_WAIT_SECS),
        transcribe_queue_lock().lock(),
    )
    .await
    .map_err(|_| busy_or_stopped_error())?;
    // 识别指示：取得排队锁后进入识别态，guard 在所有退出路径（含错误/取消/超时）恢复空闲
    let _recognizing = crate::features::indicator::begin_recognizing(recognition_kind);
    match take_decode_slot()? {
        DecodeSlot::Internal {
            generation,
            recognizer,
            stream_language,
        } => {
            transcribe_internal(
                app,
                canonical,
                generation,
                recognizer,
                stream_language,
                post_process,
            )
            .await
        }
        DecodeSlot::External {
            generation,
            endpoint,
        } => transcribe_external(app, &canonical, generation, endpoint, post_process).await,
    }
}

/// 内部模式转写：识别器取出独占使用后按代归还；取消/超时分离等待其结束再归还
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn transcribe_internal(
    app: &tauri::AppHandle,
    canonical: std::path::PathBuf,
    generation: u64,
    recognizer: sherpa_onnx::OfflineRecognizer,
    stream_language: Option<&'static str>,
    post_process: bool,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;

    // 进入解码等待即清掉陈旧取消（停服务残留的置位不应误杀下一次转写）
    take_transcribe_cancel();
    // 取消感知的等待：onnx 解码不可中断，取消/超时均分离等待其结束再按代归还，
    // 调用方提前结算（取消 200ms 内响应，超时按常量），回收前的新转写报“忙”
    let deadline = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(TRANSCRIBE_TIMEOUT_SECS))
        .unwrap_or_else(std::time::Instant::now);
    let mut task = tokio::task::spawn_blocking(move || {
        let outcome = transcribe_blocking(&recognizer, &canonical, stream_language);
        (recognizer, outcome)
    });
    let task_outcome = loop {
        tokio::select! {
            join = &mut task => {
                break join.context("transcribe task failed")?;
            }
            () = tokio::time::sleep(std::time::Duration::from_millis(TRANSCRIBE_CANCEL_POLL_MS)) => {
                if take_transcribe_cancel() {
                    tokio::spawn(async move {
                        match task.await {
                            Ok((recognizer, _)) => put_back_recognizer(generation, recognizer),
                            Err(_) => clear_busy(generation),
                        }
                    });
                    return Err(anyhow::anyhow!(TRANSCRIBE_CANCELLED_MESSAGE));
                }
                if std::time::Instant::now() >= deadline {
                    tokio::spawn(async move {
                        match task.await {
                            Ok((recognizer, _)) => put_back_recognizer(generation, recognizer),
                            Err(_) => clear_busy(generation),
                        }
                    });
                    return Err(busy_or_stopped_error()).context(format!(
                        "transcription timed out after {TRANSCRIBE_TIMEOUT_SECS}s"
                    ));
                }
            }
        }
    };
    let (recognizer, outcome) = task_outcome;
    // 归还识别器：按代归还，期间被停止或换新则直接释放旧句柄，不覆盖新状态
    put_back_recognizer(generation, recognizer);
    if !post_process {
        return outcome;
    }
    outcome.map(|result| post_process_result(app, result))
}

/// 外部模式转写：经 WebSocket 端点取文本，再套同一后处理链；
///
/// 取消/超时口径与内部模式一致（取消 200ms 内响应、超时按常量），忙位按代清理；
/// 与内部 ONNX 的分离等待不同，外部网络任务可通知取消：置位信号后等待其关闭连接退出，
/// 退出超时直接 abort，避免任务与 `busy` 长期残留。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn transcribe_external(
    app: &tauri::AppHandle,
    path: &std::path::Path,
    generation: u64,
    endpoint: String,
    post_process: bool,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;

    // 进入解码等待即清掉陈旧取消（停服务残留的置位不应误杀下一次转写）
    take_transcribe_cancel();
    let owned = path.to_owned();
    let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
    let mut task = tokio::spawn(async move {
        crate::features::external::decode_file_cancellable(&endpoint, &owned, cancel_rx).await
    });
    let deadline = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(TRANSCRIBE_TIMEOUT_SECS))
        .unwrap_or_else(std::time::Instant::now);
    let outcome = loop {
        tokio::select! {
            join = &mut task => break join,
            () = tokio::time::sleep(std::time::Duration::from_millis(TRANSCRIBE_CANCEL_POLL_MS)) => {
                if take_transcribe_cancel() {
                    cancel_external_task(&cancel_tx, &mut task, generation).await;
                    return Err(anyhow::anyhow!(TRANSCRIBE_CANCELLED_MESSAGE));
                }
                if std::time::Instant::now() >= deadline {
                    cancel_external_task(&cancel_tx, &mut task, generation).await;
                    return Err(busy_or_stopped_error()).context(format!(
                        "transcription timed out after {TRANSCRIBE_TIMEOUT_SECS}s"
                    ));
                }
            }
        }
    };
    // 占位释放：按代清忙（成功与失败路径都释放）；期间被停止则槽已空，清忙为无操作
    clear_busy(generation);
    let decoded = outcome.context("transcribe task failed")??;
    let result = TranscribeResult {
        text: decoded.text,
        audio_sec: decoded.audio_sec,
        infer_ms: decoded.infer_ms,
        segments: Vec::new(),
    };
    if !post_process {
        return Ok(result);
    }
    Ok(post_process_result(app, result))
}

/// 取消 / 超时外部网络任务：置位取消信号 → 限时等待其关闭连接退出 → 超时 abort → 清忙位
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn cancel_external_task(
    cancel_tx: &tokio::sync::watch::Sender<bool>,
    task: &mut tokio::task::JoinHandle<anyhow::Result<crate::features::external::ExternalDecode>>,
    generation: u64,
) {
    let _ = cancel_tx.send(true);
    let exit_timeout =
        std::time::Duration::from_millis(crate::features::external::TASK_EXIT_TIMEOUT_MS);
    if tokio::time::timeout(exit_timeout, &mut *task)
        .await
        .is_err()
    {
        task.abort();
        let _ = task.await;
    }
    clear_busy(generation);
}

/// 后处理纯编排：先剥原始句末标点，再词库替换，最后数字转换；片段随替换链路自然对齐
fn post_process_text(
    raw: &str,
    strip_set: &str,
    number_mode: NumberConversion,
    apply_lexicon: impl FnOnce(&str) -> (String, Vec<TextSegment>),
) -> (String, Vec<TextSegment>) {
    let stripped = crate::features::output::strip_trailing_punct(raw, strip_set);
    let (text, segments) = apply_lexicon(stripped);
    // 数字转换只作用于词库未改动的区间：词库 `Replacement` 区已定稿，跳过以免两层痕迹叠加
    crate::features::number_conversion::apply_number_detailed(&text, segments, number_mode)
}

/// 句末剥离 → 词库后处理 → 数字转换：与投递文本同口径，记录、回显、投递三处一致；内外模式共用
fn post_process_result(app: &tauri::AppHandle, mut result: TranscribeResult) -> TranscribeResult {
    let strip_set = crate::cores::config::load_strip_trailing_punct(app);
    let number_mode = crate::cores::config::load_number_conversion(app);
    let (text, segments) = post_process_text(&result.text, &strip_set, number_mode, |stripped| {
        crate::features::lexicon::apply_lexicon_detailed(app, stripped)
    });
    result.text = text;
    result.segments = segments;
    result
}

/// 转写音频文件；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn transcribe_file(
    _app: &tauri::AppHandle,
    _path: &str,
) -> anyhow::Result<TranscribeResult> {
    Err(anyhow::anyhow!("transcription is not supported on mobile"))
}

/// 转写音频文件（原始文本版）；移动端无此能力，直接返回错误
#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn transcribe_file_raw(
    _app: &tauri::AppHandle,
    _path: &str,
) -> anyhow::Result<TranscribeResult> {
    Err(anyhow::anyhow!("transcription is not supported on mobile"))
}

/// 转写实现（阻塞）：读 wav → 解码 → 取文本；空结果按空字符串返回，不算失败
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn transcribe_blocking(
    recognizer: &sherpa_onnx::OfflineRecognizer,
    path: &std::path::Path,
    stream_language: Option<&str>,
) -> anyhow::Result<TranscribeResult> {
    use anyhow::Context;

    let wave =
        sherpa_onnx::Wave::read(&path.to_string_lossy()).context("failed to read wav file")?;
    // 音频时长只用于展示，超长音频的尾数精度可接受
    #[allow(clippy::cast_precision_loss)]
    let audio_sec = wave.samples().len() as f64 / f64::from(wave.sample_rate());
    let stream = recognizer.create_stream();
    // Qwen3-ASR 的语言只能按 stream 传入；其他模型族此值为 `None`，不碰 stream 选项
    if let Some(language) = stream_language {
        stream.set_option("language", language);
    }
    let started = std::time::Instant::now();
    stream.accept_waveform(wave.sample_rate(), wave.samples());
    recognizer.decode(&stream);
    let infer_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let text = stream
        .get_result()
        .map_or_default(|result| result.text.trim().to_owned());
    Ok(TranscribeResult {
        text,
        audio_sec: (audio_sec * 100.0).round() / 100.0,
        infer_ms: u32::try_from(infer_ms).unwrap_or(u32::MAX),
        segments: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_defaults_to_stopped() {
        // 全局单例被其他用例污染时跳过：状态只读不断言运行态
        let current = status();
        if current.state == ServiceState::Stopped {
            assert_eq!(current.model_id, None);
            assert_eq!(current.display_name, None);
        }
    }

    #[test]
    fn transcribe_busy_message_is_stable() {
        // 前端 `isTranscribeBusyFailure` 硬编码同一字面量，改名需两端同步
        assert_eq!(TRANSCRIBE_BUSY_MESSAGE, "transcription already in progress");
        assert_eq!(SERVICE_STARTING_MESSAGE, "service is starting, please wait");
        assert_eq!(TRANSCRIBE_CANCELLED_MESSAGE, "transcription cancelled");
    }

    #[test]
    fn generation_ids_increase_monotonically() {
        assert!(next_generation() < next_generation());
    }

    #[test]
    fn take_decode_slot_rejects_stopped_service() {
        // 全局单例被其他用例污染（运行中）时跳过：取出会真的占住解码位
        if status().state != ServiceState::Stopped {
            return;
        }
        let Err(err) = take_decode_slot() else {
            panic!("stopped service must refuse take")
        };
        assert!(format!("{err:#}").contains("service is not running"));
        // 拒绝路径不碰槽位：快照仍为停止态
        assert_eq!(status().state, ServiceState::Stopped);
    }

    #[test]
    fn clear_placeholder_ignores_empty_slot() {
        if status().state != ServiceState::Stopped {
            return;
        }
        // 空槽清占位必须是空操作：不 panic、不改变停止态
        clear_placeholder(u64::MAX);
        assert_eq!(status().state, ServiceState::Stopped);
    }

    #[test]
    fn num_cpus_is_positive() {
        assert!(num_cpus() >= 1);
    }

    #[test]
    fn language_hints_map_per_model_family() {
        use crate::features::models::{ModelCategory, find_spec};

        let sense = find_spec("sense-voice-int8").expect("sense voice spec");
        assert_eq!(sense_voice_language(sense, AsrLanguage::Auto), "auto");
        assert_eq!(sense_voice_language(sense, AsrLanguage::Chinese), "zh");

        // 粤语增强款保留 yue，不强制普通话，避免识别质量下降
        let yue = find_spec("sense-voice-yue-int8").expect("yue spec");
        assert_eq!(sense_voice_language(yue, AsrLanguage::Chinese), "yue");

        assert_eq!(funasr_nano_language(AsrLanguage::Auto), None);
        assert_eq!(funasr_nano_language(AsrLanguage::Chinese), Some("中文"));
        assert_eq!(qwen3_stream_language(AsrLanguage::Auto), None);
        assert_eq!(qwen3_stream_language(AsrLanguage::Chinese), Some("Chinese"));
        assert_eq!(
            stream_language_for(ModelCategory::Qwen3Asr, AsrLanguage::Chinese),
            Some("Chinese")
        );
        assert_eq!(
            stream_language_for(ModelCategory::SenseVoice, AsrLanguage::Chinese),
            None
        );
    }

    #[test]
    fn config_applies_chinese_hints() {
        use crate::features::models::find_spec;

        let dir = std::path::Path::new("/models");
        let sense = find_spec("sense-voice-int8").expect("sense voice spec");
        let sense = build_recognizer_config(sense, dir, AsrLanguage::Chinese);
        assert_eq!(
            sense.model_config.sense_voice.language.as_deref(),
            Some("zh")
        );

        let nano = find_spec("funasr-nano-int8").expect("funasr spec");
        let nano = build_recognizer_config(nano, dir, AsrLanguage::Chinese);
        assert_eq!(
            nano.model_config.funasr_nano.language.as_deref(),
            Some("中文")
        );
        assert_eq!(nano.model_config.funasr_nano.itn, 1);
        // Rust binding 默认 0/1.0/1.0/0，必须显式覆盖为贪心解码
        assert_eq!(nano.model_config.funasr_nano.max_new_tokens, 512);
        assert_eq!(nano.model_config.funasr_nano.temperature, 1e-6);
        assert_eq!(nano.model_config.funasr_nano.top_p, 0.8);
        assert_eq!(nano.model_config.funasr_nano.seed, 42);

        // 自动模式不指定语言，保持上游默认行为
        let auto = find_spec("funasr-nano-int8").expect("funasr spec");
        let auto = build_recognizer_config(auto, dir, AsrLanguage::Auto);
        assert_eq!(auto.model_config.funasr_nano.language, None);

        let qwen = find_spec("qwen3-0.6b-int8").expect("qwen3 spec");
        let qwen = build_recognizer_config(qwen, dir, AsrLanguage::Chinese);
        assert!(qwen.model_config.qwen3_asr.tokenizer.is_some());
    }

    #[test]
    fn verbatim_prefix_strips_disk_and_unc() {
        assert_eq!(
            strip_verbatim_prefix_str(r"\\?\C:\AppData\records\a.wav"),
            r"C:\AppData\records\a.wav"
        );
        assert_eq!(
            strip_verbatim_prefix_str(r"\\?\UNC\pc\share\a.wav"),
            r"\\pc\share\a.wav"
        );
        assert_eq!(strip_verbatim_prefix_str("/tmp/a.wav"), "/tmp/a.wav");
    }

    #[test]
    fn windows_within_ignores_prefix_and_case() {
        use std::path::Path;
        // 录制路径带 `\\?\` 前缀、根目录大小写不一致，仍算目录内
        assert!(within_dir_windows(
            Path::new(r"\\?\C:\Users\A\AppData\records\a.wav"),
            Path::new(r"c:\users\a\appdata"),
        ));
        // 前缀名相近但组件不同，不算目录内
        assert!(!within_dir_windows(
            Path::new(r"C:\AppDataEvil\a.wav"),
            Path::new(r"C:\AppData"),
        ));
        assert!(!within_dir_windows(
            Path::new(r"C:\Other\a.wav"),
            Path::new(r"C:\AppData"),
        ));
    }

    #[test]
    fn within_dir_rejects_sibling_prefix() {
        use std::path::Path;
        assert!(is_within_dir(
            Path::new("/tmp/app/records/a.wav"),
            Path::new("/tmp/app"),
        ));
        assert!(!is_within_dir(
            Path::new("/tmp/app-evil/a.wav"),
            Path::new("/tmp/app"),
        ));
        assert!(!is_within_dir(
            Path::new("/tmp/other/a.wav"),
            Path::new("/tmp/app")
        ));
    }

    #[test]
    fn post_process_strips_before_lexicon_and_keeps_inserted_punctuation() {
        let mut seen = String::new();
        let (text, segments) = post_process_text(
            "你好标点句号。",
            "。",
            NumberConversion::Off,
            |stripped| {
                seen = stripped.to_owned();
                ("你好。".to_owned(), Vec::new())
            },
        );
        assert_eq!(seen, "你好标点句号");
        assert_eq!(text, "你好。");
        assert_eq!(segments, Vec::new());
    }

    #[test]
    fn post_process_runs_number_conversion_after_lexicon() {
        let (text, segments) =
            post_process_text("共一百", "", NumberConversion::Digits, |stripped| {
                (stripped.to_owned(), Vec::new())
            });
        assert_eq!(text, "共100");
        assert_ne!(segments, Vec::new());
    }

    #[test]
    fn post_process_handles_empty_text_after_strip() {
        let (text, segments) =
            post_process_text("。", "。", NumberConversion::Digits, |stripped| {
                assert_eq!(stripped, "");
                (stripped.to_owned(), Vec::new())
            });
        assert_eq!(text, "");
        assert_eq!(segments, Vec::new());
    }
}
