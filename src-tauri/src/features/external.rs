#![cfg(not(any(target_os = "android", target_os = "ios")))]
//! 外部语音服务：拉起用户本机的 `sherpa-onnx-offline-websocket-server` 进程，
//! 经本机回环 `ws` 转写（GPU 加速走这里）。
//!
//! 具体业务功能，故放在 `features`；只能依赖 `cores`（配置、受管子进程）。
//! 进程句柄由 `cores::supervised_child` 单槽位托管，停止服务与退出进程两路都会查杀。
//! 参数组装见 `args`，进程与就绪轮询见 `server`，WebSocket 线协议见 `ws`。

mod args;
mod server;
mod ws;

pub use args::{build_server_args, resolve_threads};
pub use server::{SERVER_LOG_FILE_NAME, local_endpoint, spawn_and_wait_ready, validate_program};
pub use ws::{ExternalDecode, TASK_EXIT_TIMEOUT_MS, decode_file_cancellable};
