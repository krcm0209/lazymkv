//! What a network drive of the user is called. A program with raised rights does not see the drives that the user
//! connected, but the registry names those that Windows connects again at each sign-in.

use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_NOEXPAND, RRF_RT_REG_SZ};

use super::registry_text;
use crate::shares::share_of;

/// What the user's network drive `letter` stands for: a share (`\\server\share`) or a folder on one. None when the
/// registry names no such drive or something else than a share. Def: the app's set-up, task 4. Use: the same, task 15.
pub fn network_drive(letter: char) -> Option<String> {
    name_below("Network", letter)
}

/// `network_drive`, with the drives' keys below the user's key `network`.
fn name_below(network: &str, letter: char) -> Option<String> {
    // With `real_user_sid()` of krcm0209/lazymkv#163 this reads `HKEY_USERS\<that SID>` instead.
    let key = format!(r"{network}\{letter}");
    let name = registry_text(HKEY_CURRENT_USER, &key, "RemotePath", RRF_RT_REG_SZ | RRF_NOEXPAND)?;
    String::from_utf16(&name).ok().filter(|name| share_of(name).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::ScratchKey;

    #[test]
    fn an_unknown_letter_has_no_name() {
        assert_eq!(network_drive('1'), None);
        let network = ScratchKey::new("network");
        assert_eq!(name_below(network.path(), 'Z'), None);
        network.set("Z", "RemotePath", "REG_SZ", r"\\homeserver\media");
        assert_eq!(name_below(network.path(), 'Y'), None);
    }

    #[test]
    fn a_network_drive_is_read_from_the_registry() {
        let network = ScratchKey::new("network");
        // The second one stands for a folder of its share, and the whole name counts.
        for share in [r"\\homeserver\media", r"\\homeserver\media\films"] {
            network.set("Z", "RemotePath", "REG_SZ", share);
            assert_eq!(name_below(network.path(), 'Z').as_deref(), Some(share));
        }
    }

    #[test]
    fn a_name_that_is_no_shares_is_not_given() {
        let network = ScratchKey::new("network");
        network.set("Z", "ProviderName", "REG_SZ", r"\\homeserver\media");
        assert_eq!(name_below(network.path(), 'Z'), None);
        for other in ["https://homeserver/media", r"D:\Movies", r"\\homeserver", ""] {
            network.set("Z", "RemotePath", "REG_SZ", other);
            assert_eq!(name_below(network.path(), 'Z'), None, "{other}");
        }
        // The second one reads as a share's name, filled in from the environment or not, so its type must refuse it.
        for (kind, data) in [("REG_DWORD", "1"), ("REG_EXPAND_SZ", r"\\homeserver\%USERNAME%")] {
            network.set("Z", "RemotePath", kind, data);
            assert_eq!(name_below(network.path(), 'Z'), None, "{kind}");
        }
    }
}
