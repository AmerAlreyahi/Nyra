// SPDX-License-Identifier: GPL-3.0-or-later
//! This computer's name, and whether its connection to the internet is a metered one. Blocking: a worker thread's.

/// What the user called this computer; `None`: it does not say.
pub fn name() -> Option<String> {
    let name = imp::name()?;
    // (macOS and some networks add where it is: "amal.local")
    let name = name.split('.').next().unwrap_or_default().trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// `None`: the system does not say.
pub fn is_metered() -> Option<bool> {
    imp::is_metered()
}

#[cfg(unix)]
mod imp {
    pub fn name() -> Option<String> {
        let mut buf = [0u8; 256];
        // SAFETY: a buffer of its own length; the last byte stays 0.
        let r = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) };
        let end = buf.iter().position(|b| *b == 0)?;
        (r == 0).then(|| String::from_utf8_lossy(&buf[..end]).into_owned())
    }

    /// NetworkManager's word (1 yes, 2 no, 3 and 4 the same as a guess, 0 unknown).
    #[cfg(target_os = "linux")]
    pub fn is_metered() -> Option<bool> {
        const NAME: &str = "org.freedesktop.NetworkManager";
        let bus = zbus::blocking::Connection::system().ok()?;
        let nm = zbus::blocking::Proxy::new(&bus, NAME, "/org/freedesktop/NetworkManager", NAME);
        match nm.ok()?.get_property::<u32>("Metered").ok()? {
            1 | 3 => Some(true),
            2 | 4 => Some(false),
            _ => None,
        }
    }

    // ponytail: macOS tells it (Low Data Mode, a phone's hotspot) through Network.framework's path monitor alone,
    // a C API with blocks: bind it when someone on a Mac asks.
    #[cfg(not(target_os = "linux"))]
    pub fn is_metered() -> Option<bool> {
        None
    }
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Networking::NetworkListManager::{INetworkCostManager, NetworkListManager};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };

    pub fn name() -> Option<String> {
        std::env::var("COMPUTERNAME").ok()
    }

    /// Windows' own cost of the connection (NLM_CONNECTION_COST: fixed, by use, over the limit, roaming).
    pub fn is_metered() -> Option<bool> {
        const COSTS: u32 = 0x2 | 0x4 | 0x10000 | 0x40000;
        // SAFETY: plain flags; torn down below only when this call set it up.
        let ours = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let cost = (|| {
            // SAFETY: the class and interface are the system's own; COM is up on this thread.
            let m: INetworkCostManager =
                unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL) }.ok()?;
            let mut cost = 0;
            // SAFETY: `cost` lives through the call; no address: the whole machine's.
            unsafe { m.GetCost(&mut cost, std::ptr::null()) }.ok()?;
            Some(cost & COSTS != 0)
        })();
        if ours {
            // SAFETY: paired with the successful CoInitializeEx above, its objects gone.
            unsafe { CoUninitialize() };
        }
        cost
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ac_sync_8_the_computer_has_a_name_and_answers_about_its_line() {
        let name = super::name().expect("a computer without a name");
        assert!(!name.contains('.') && !name.trim().is_empty(), "{name}");
        eprintln!("{name}: metered {:?}", super::is_metered());
    }
}
