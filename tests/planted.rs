//! Mistakes Clippy must catch. If its settings change so that it no longer does, the
//! expectation is unmet, and the check fails.

#[expect(clippy::await_holding_lock)]
async fn _holds_a_lock_while_waiting(lock: &std::sync::Mutex<()>) {
    let _held = lock.lock().unwrap();
    std::future::ready(()).await;
}

#[expect(clippy::eq_op)]
fn _compares_a_value_with_itself(value: u8) -> bool {
    value == value
}

#[expect(clippy::dbg_macro)]
fn _debugs() {
    dbg!();
}
