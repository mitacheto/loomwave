//! Loomwave's side of the CLAP host callbacks. None of them block: requests
//! from the plugin set flags that the main thread reads later.

use std::sync::atomic::{AtomicBool, Ordering};

use clack_host::prelude::{HostHandlers, HostInfo, SharedHandler};

pub struct LoomwaveHost;

impl HostHandlers for LoomwaveHost {
    type Shared<'a> = HostShared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

/// Data any plugin thread may touch.
#[derive(Default)]
pub struct HostShared {
    callback_requested: AtomicBool,
    restart_requested: AtomicBool,
}

impl HostShared {
    /// True once per `request_callback` from the plugin.
    pub fn take_callback_request(&self) -> bool {
        self.callback_requested.swap(false, Ordering::AcqRel)
    }

    pub fn restart_requested(&self) -> bool {
        self.restart_requested.load(Ordering::Acquire)
    }
}

impl SharedHandler<'_> for HostShared {
    fn request_restart(&self) {
        self.restart_requested.store(true, Ordering::Release);
    }

    fn request_process(&self) {
        // Loomwave calls every plugin on every block, so there is nothing to wake.
    }

    fn request_callback(&self) {
        self.callback_requested.store(true, Ordering::Release);
    }
}

pub fn host_info() -> HostInfo {
    HostInfo::new(
        "Loomwave",
        "Loomwave",
        "https://github.com/mitacheto/loomwave",
        env!("CARGO_PKG_VERSION"),
    )
    .expect("the host strings contain no NUL byte")
}
