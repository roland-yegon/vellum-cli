//! Cooperative shutdown on termination signals.

use std::{
    io,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    flag::register,
};

static SHUTDOWN: OnceLock<Arc<AtomicBool>> = OnceLock::new();

/// Registers signal handlers that only set a flag; the event loop notices it
/// within its poll timeout and exits normally, allowing terminal cleanup.
pub fn install() -> io::Result<()> {
    let flag = Arc::new(AtomicBool::new(false));
    register(SIGTERM, Arc::clone(&flag))?;
    register(SIGHUP, Arc::clone(&flag))?;
    register(SIGINT, Arc::clone(&flag))?;
    let _ = SHUTDOWN.set(flag);
    Ok(())
}

pub fn requested() -> bool {
    SHUTDOWN
        .get()
        .is_some_and(|flag| flag.load(Ordering::SeqCst))
}
