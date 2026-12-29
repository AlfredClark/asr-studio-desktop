//! 外部服务进程管理：校验程序路径、预检端口、拉起进程并就绪轮询。

use anyhow::Context;

use super::ws::{CLOSE_TIMEOUT_MS, CONNECT_TIMEOUT_SECS};

/// 外部服务就绪轮询间隔毫秒
const HEALTH_POLL_MS: u64 = 200;
/// 外部服务启动超时秒：大模型冷加载兜底，超时查杀并报错
const STARTUP_TIMEOUT_SECS: u64 = 300;
/// 服务日志文件名：落应用数据目录，避免在进程工作目录写 `./log.txt`
pub const SERVER_LOG_FILE_NAME: &str = "external-server.log";

/// 校验服务端程序路径：空串视为未配置，不存在或非文件直接拒绝（`spawn` 的报错更晦涩）
pub fn validate_program(program: &str) -> anyhow::Result<()> {
    if program.trim().is_empty() {
        anyhow::bail!("external server path is not configured");
    }
    if !std::path::Path::new(program).is_file() {
        anyhow::bail!("external server program not found: {program}");
    }
    Ok(())
}

/// 本机模式服务端点 URL：当前只生成本机回环，入口已按 URL 设计，后续可扩展远程服务
pub fn local_endpoint(port: u16) -> String {
    format!("ws://127.0.0.1:{port}")
}

/// 端口预检：已被占用直接拒绝，避免误杀用户手动起的服务；
///
/// 预检与服务端实际绑定之间存在竞态，兜底靠就绪轮询超时（服务端绑不上端口就永远不就绪）
fn ensure_port_free(port: u16) -> anyhow::Result<()> {
    match std::net::TcpListener::bind(("127.0.0.1", port)) {
        Ok(_) => Ok(()),
        Err(_) => anyhow::bail!(
            "port {port} is already in use, pick another one or stop the existing service"
        ),
    }
}

/// 拉起服务端进程并等到就绪：日志落应用数据目录；就绪超时查杀并报错；
///
/// 进程句柄进 `supervised_child` 单槽位托管，停止服务与退出进程两路都会查杀
pub async fn spawn_and_wait_ready(
    program: &str,
    args: &[String],
    port: u16,
    endpoint: &str,
    log_path: &std::path::Path,
) -> anyhow::Result<()> {
    ensure_port_free(port)?;
    let log = std::fs::File::create(log_path).with_context(|| {
        format!(
            "failed to create external server log: {}",
            log_path.display()
        )
    })?;
    let child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().context("failed to dup server log handle")?)
        .stderr(log)
        .spawn()
        .context("failed to launch external server (check program path and execute permission)")?;
    crate::cores::supervised_child::set_child(child);
    if let Err(err) = wait_until_ready(endpoint).await {
        crate::cores::supervised_child::kill_child();
        return Err(err);
    }
    Ok(())
}

/// 就绪轮询：直连 `ws` 握手，通即就绪；每次握手受建连超时约束，总等待受启动 deadline 约束；
/// 超时按启动失败结算（调用方负责查杀）
async fn wait_until_ready(endpoint: &str) -> anyhow::Result<()> {
    wait_until_ready_with(
        endpoint,
        std::time::Duration::from_secs(STARTUP_TIMEOUT_SECS),
        std::time::Duration::from_secs(CONNECT_TIMEOUT_SECS),
        std::time::Duration::from_millis(HEALTH_POLL_MS),
    )
    .await
}

/// 就绪轮询参数化实现：单测注入短超时验证每次握手与总 deadline 均生效
async fn wait_until_ready_with(
    endpoint: &str,
    total_timeout: std::time::Duration,
    connect_timeout: std::time::Duration,
    poll_interval: std::time::Duration,
) -> anyhow::Result<()> {
    let deadline = std::time::Instant::now()
        .checked_add(total_timeout)
        .unwrap_or_else(std::time::Instant::now);
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            anyhow::bail!(
                "external server did not become ready within {}s ({endpoint})",
                total_timeout.as_secs()
            );
        }
        let attempt_timeout = connect_timeout.min(remaining);
        if let Ok(Ok((mut ws, _))) =
            tokio::time::timeout(attempt_timeout, tokio_tungstenite::connect_async(endpoint)).await
        {
            let _ = tokio::time::timeout(
                std::time::Duration::from_millis(CLOSE_TIMEOUT_MS),
                ws.close(None),
            )
            .await;
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            anyhow::bail!(
                "external server did not become ready within {}s ({endpoint})",
                total_timeout.as_secs()
            );
        }
        tokio::time::sleep(poll_interval.min(remaining)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_validation_rejects_blank_and_missing() {
        assert!(validate_program("").is_err());
        assert!(validate_program("   ").is_err());
        assert!(validate_program("/definitely/not/a/server/binary").is_err());
    }

    #[test]
    fn occupied_port_fails_precheck() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("ephemeral port binds");
        let port = listener.local_addr().expect("listener has addr").port();
        assert!(ensure_port_free(port).is_err());
    }

    async fn bind_mock_server() -> (tokio::net::TcpListener, String) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock ws server");
        let port = listener.local_addr().expect("mock addr").port();
        (listener, format!("ws://127.0.0.1:{port}"))
    }

    #[tokio::test]
    async fn ready_handshake_hang_respects_total_deadline() {
        let (_listener, endpoint) = bind_mock_server().await;
        let started = std::time::Instant::now();
        let result = wait_until_ready_with(
            &endpoint,
            std::time::Duration::from_millis(180),
            std::time::Duration::from_millis(40),
            std::time::Duration::from_millis(20),
        )
        .await
        .expect_err("handshake hang must not become ready");
        assert!(
            result.to_string().contains("did not become ready"),
            "unexpected error: {result:#}"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}
