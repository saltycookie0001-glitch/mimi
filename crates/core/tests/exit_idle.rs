//! Nothing to write: the exit saves answer without a thread, so even a limit of zero names no store.

#[test]
fn idle_stores_are_not_reported() {
    assert_eq!(mimi_core::flush_failed(std::time::Duration::ZERO), [""; 0]);
}
