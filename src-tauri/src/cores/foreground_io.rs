//! 前台输入阻塞互斥：剪贴板输出、模拟按键与选中文本抓取共用一把进程级锁。
//!
//! 前端 Promise 队列是编排层，本锁是后端兜底：即使多个命令并发到达，剪贴板与
//! 模拟按键也不会互相污染。锁必须在 `spawn_blocking` 的任务内、阻塞调用前后持有，
//! 禁止跨越 async `await` 持锁（`std::sync::MutexGuard` 也不是 `Send`）。

use std::sync::{Mutex, MutexGuard, OnceLock};

/// 取锁失败（前序持有者 panic 毒化）时记日志并恢复内部值，避免一次 panic 永久卡死输出
fn lock_recovering(mutex: &Mutex<()>) -> MutexGuard<'_, ()> {
    mutex.lock().unwrap_or_else(|poison| {
        log::error!("foreground io lock poisoned, continuing with recovered guard");
        poison.into_inner()
    })
}

/// 全局前台输入锁
fn foreground_io_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// 获取进程级前台输入互斥锁；调用方必须在阻塞任务内持有
pub fn lock() -> MutexGuard<'static, ()> {
    lock_recovering(foreground_io_lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex as StdMutex};
    use std::time::Duration;

    #[test]
    fn lock_serializes_concurrent_callers() {
        let mutex = Arc::new(StdMutex::new(()));
        let guard = lock_recovering(&mutex);
        let (started_tx, started_rx) = mpsc::channel();
        let (acquired_tx, acquired_rx) = mpsc::channel();
        let worker_mutex = Arc::clone(&mutex);
        let worker = std::thread::spawn(move || {
            started_tx.send(()).expect("start signal");
            let _guard = lock_recovering(&worker_mutex);
            acquired_tx.send(()).expect("acquire signal");
        });

        started_rx.recv().expect("worker started");
        // 前序锁仍被持有：后来者必须阻塞，不能提前进入
        assert!(acquired_rx.recv_timeout(Duration::from_millis(80)).is_err());
        drop(guard);
        acquired_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("worker acquires after release");
        worker.join().expect("worker exits");
    }

    #[test]
    fn poisoned_lock_recovers_inner_guard() {
        let mutex = StdMutex::new(());
        let poison_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = mutex.lock().expect("first lock");
            panic!("poison the mutex");
        }));
        assert!(poison_result.is_err());
        assert!(mutex.is_poisoned());

        // 毒化后仍可获取锁并读写，不抛错
        {
            let _guard = lock_recovering(&mutex);
        }
        assert!(
            mutex.lock().is_err(),
            "poison flag stays but acquisition works"
        );
    }

    #[test]
    fn global_lock_reacquires_after_release() {
        {
            let _guard = lock();
        }
        let _guard = lock();
    }
}
