//! Stands in for `tauri::async_runtime`: one process-wide multi-thread tokio runtime that also works outside an async context.

use std::sync::LazyLock;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

static RT: LazyLock<Runtime> = LazyLock::new(|| Runtime::new().expect("tokio runtime"));

pub fn block_on<F: std::future::Future>(f: F) -> F::Output {
    RT.block_on(f)
}

pub fn spawn_blocking<F, R>(f: F) -> JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    RT.spawn_blocking(f)
}

pub fn spawn<F>(f: F) -> JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    RT.spawn(f)
}
