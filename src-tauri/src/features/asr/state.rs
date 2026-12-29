//! 服务单例槽位、代际、取消标志、解码位与占位清理。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use super::types::{ServiceBackendKind, ServiceState, ServiceStatus};

/// 服务后端：内嵌识别器常驻本进程内存，外部进程跑在本机回环上（句柄由
/// `cores::supervised_child` 单槽位托管，停止服务与退出进程两路都会查杀）
pub enum ServiceBackend {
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
pub struct LoadedService {
    pub model_id: &'static str,
    pub display_name: &'static str,
    pub load_ms: u64,
    pub backend: ServiceBackend,
    /// 是否有转写正在占用解码位；内部模式为“取出未归还”，外部模式为“占位中”，
    /// 两种语义共用同一互斥，调用方提示口径一致
    pub busy: bool,
    /// 服务代际：每次 `start` 占位即领新号；停启交错时旧任务的归还/清理只认同代，
    /// 跨代写入一律丢弃（旧识别器不塞进新服务，新占位不被旧失败清掉）
    pub generation: u64,
}

/// 领新代际号；`wrapping` 防极端长运行回绕（回绕后仍靠“槽空 + 同代”双条件兜底）
pub fn next_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};

    static GENERATION: AtomicU64 = AtomicU64::new(0);
    GENERATION.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

/// 转写取消标志：`cancel_transcription` 置位，运行中的转写轮询到后提前结算；
/// 一次置位只消费一次（`take` 即清零），排队中的后来者不受牵连。
pub fn transcribe_cancel_flag() -> &'static AtomicBool {
    static CANCEL: OnceLock<AtomicBool> = OnceLock::new();
    CANCEL.get_or_init(|| AtomicBool::new(false))
}

/// 请求取消当前转写：幂等，无运行中转写时置位保留到下一次转写启动即消费
/// （调用方为取消命令与 `stop`，后者停服务同时中断等待中的转写结算）。
pub fn request_cancel_transcription() {
    transcribe_cancel_flag().store(true, Ordering::SeqCst);
}

/// 取走一次取消请求；返回真表示本次等待应提前结算
pub fn take_transcribe_cancel() -> bool {
    transcribe_cancel_flag().swap(false, Ordering::SeqCst)
}

/// 转写忙错误：与前端 `isTranscribeBusyFailure` 的同字面量会合，改名需两端同步
/// （`transcribe_busy_message_is_stable` 测试锁定取值）
pub const TRANSCRIBE_BUSY_MESSAGE: &str = "transcription already in progress";
/// 转写取消：前端取消按钮与 `stop` 联动的结算口径，改名需两端同步
pub const TRANSCRIBE_CANCELLED_MESSAGE: &str = "transcription cancelled";
/// 取消轮询步长：转写等待以此步长检查取消标志，200ms 内响应取消
pub const TRANSCRIBE_CANCEL_POLL_MS: u64 = 200;
/// 启动中错误：服务占位加载时转写直接拒绝，不与“忙”混淆
pub const SERVICE_STARTING_MESSAGE: &str = "service is starting, please wait";
/// 识别器加载超时秒：2GB 级大模型慢盘加载兜底，超时清占位并分离回收后台句柄
pub const LOAD_TIMEOUT_SECS: u64 = 900;
/// 单次转写超时秒：onnx 解码不可中断，超时后分离等待其结束再归还，服务保持可用
pub const TRANSCRIBE_TIMEOUT_SECS: u64 = 900;

/// 转写排队等待秒：前序转写未归还时后来者排队而非直接报忙，超限才报忙
pub const QUEUE_WAIT_SECS: u64 = 60;

/// 超时常量编译期断言：0 会让 `timeout` 立刻超时，服务永远不可用
const _: () = {
    assert!(LOAD_TIMEOUT_SECS > 0);
    assert!(TRANSCRIBE_TIMEOUT_SECS > 0);
    assert!(QUEUE_WAIT_SECS > 0);
};

pub fn service_lock() -> &'static Mutex<Option<LoadedService>> {
    static SERVICE: OnceLock<Mutex<Option<LoadedService>>> = OnceLock::new();
    SERVICE.get_or_init(|| Mutex::new(None))
}

pub fn lock_service() -> std::sync::MutexGuard<'static, Option<LoadedService>> {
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

/// 转写排队锁：并发转写按 FIFO 串行而非直接报忙；`take/put` 仍在临界区内执行，
/// 停止服务不经此锁（`stop` 直接清空槽位，排队者随后取到“未运行”）
pub fn transcribe_queue_lock() -> &'static tokio::sync::Mutex<()> {
    static QUEUE: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    QUEUE.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// 解码位：内部模式独占识别器句柄，外部模式占忙位后经 `ws` 取文本；
///
/// 调用方负责按代归还（内部 `put_back_recognizer`、外部 `clear_busy`），
/// 超时分离回收同样按代处理。
pub enum DecodeSlot {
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
pub fn take_decode_slot() -> anyhow::Result<DecodeSlot> {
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
pub fn put_back_recognizer(generation: u64, recognizer: sherpa_onnx::OfflineRecognizer) {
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
pub fn clear_busy(generation: u64) {
    if let Some(service) = lock_service().as_mut()
        && service.generation == generation
    {
        service.busy = false;
    }
}

/// 后端是否已就绪（运行中）：内部看识别器是否就位，外部看 `ready` 标记
pub const fn is_backend_ready(backend: &ServiceBackend) -> bool {
    match backend {
        ServiceBackend::Internal { recognizer, .. } => recognizer.is_some(),
        ServiceBackend::External { ready, .. } => *ready,
    }
}

/// 清启动占位：只认“同代且仍为空槽”（加载中）；停启交错产生的新占位不受旧失败牵连
pub fn clear_placeholder(generation: u64) {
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
pub fn clear_placeholder_and_refresh(app: &tauri::AppHandle, generation: u64) {
    clear_placeholder(generation);
    crate::cores::tray::refresh_menu(app);
}

/// 排队/转写超时的错误口径：停止态报“未运行”，运行态才报忙，避免误导等待
pub fn busy_or_stopped_error() -> anyhow::Error {
    if lock_service().is_none() {
        anyhow::anyhow!("service is not running")
    } else {
        anyhow::anyhow!(TRANSCRIBE_BUSY_MESSAGE)
    }
}
