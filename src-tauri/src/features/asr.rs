//! 语音识别服务门面：类型、状态、识别器、生命周期与转写拆为子模块。
#![allow(unused_imports)]

mod lifecycle;
mod recognizer;
mod state;
mod transcribe;
mod types;

#[cfg(test)]
mod tests;

pub use lifecycle::{
    start, stop, sync_directive_shortcut, sync_quick_lexicon_shortcut, sync_voice_shortcut,
};
pub use recognizer::{
    build_recognizer_config, funasr_nano_language, num_cpus, qwen3_stream_language,
    sense_voice_language, stream_language_for, transcribe_blocking,
};
pub use state::{
    DecodeSlot, LOAD_TIMEOUT_SECS, LoadedService, QUEUE_WAIT_SECS, SERVICE_STARTING_MESSAGE,
    ServiceBackend, TRANSCRIBE_BUSY_MESSAGE, TRANSCRIBE_CANCEL_POLL_MS,
    TRANSCRIBE_CANCELLED_MESSAGE, TRANSCRIBE_TIMEOUT_SECS, busy_or_stopped_error, clear_busy,
    clear_placeholder, clear_placeholder_and_refresh, is_backend_ready, lock_service,
    next_generation, put_back_recognizer, request_cancel_transcription, service_lock, status,
    take_decode_slot, take_transcribe_cancel, transcribe_cancel_flag, transcribe_queue_lock,
};
pub use transcribe::{
    is_within_dir, post_process_result, post_process_text, strip_verbatim_prefix_str,
    transcribe_file, transcribe_file_raw, within_dir_windows,
};
pub use types::{ServiceBackendKind, ServiceState, ServiceStatus, TranscribeResult};
