//! A server for the files of the viewer's pack, for who has one: its address is a setting, empty at
//! first, and nothing here is done without it. The program that fetches files (`fetched.rs`,
//! `decoder_update.rs`) is told the address, and reads the password from its standard input, so
//! that it is in no list of running programs and in no log.
//!
//! The password is in the system's credential store, for each host its own. An address that was
//! changed or mistyped has none until the user gives it one.

use std::path::Path;

use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};

/// Beside the decoder, from the first version on that knows of servers.
const FETCHER: &str = "ovr-fetch";
/// Of the program that fetches it: the commit it was built from.
const FETCHER_OF: &str = "ovr-fetch.txt";

/// The host that an address names, with its port. None: a password may not go there.
pub fn host(address: &str) -> Option<String> {
    let rest = address.trim().strip_prefix("https://")?;
    let host = rest.split('/').next()?;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b".-:".contains(&b);
    (!host.is_empty() && host.bytes().all(plain)).then(|| host.to_ascii_lowercase())
}

/// Where passwords are kept.
pub trait Passwords {
    fn get(&self, host: &str) -> Option<String>;
    fn set(&self, host: &str, password: &str) -> Result<(), String>;
}

/// The system's credential store.
pub struct Vault;

impl Vault {
    fn entry(host: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new("overseer-files", host).map_err(|e| format!("credential store: {e}"))
    }
}

impl Passwords for Vault {
    fn get(&self, host: &str) -> Option<String> {
        Self::entry(host).ok()?.get_password().ok()
    }
    /// An empty one: it is forgotten.
    fn set(&self, host: &str, password: &str) -> Result<(), String> {
        let entry = Self::entry(host)?;
        let done = if password.is_empty() {
            entry.delete_credential()
        } else {
            entry.set_password(password)
        };
        match done {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("credential store: {e}")),
        }
    }
}

/// What the program needs to ask the server. (No `Debug`: it is never shown.)
#[derive(Clone)]
pub struct Access {
    address: String,
    password: String,
}

impl Access {
    /// None: there is no server. Without a password for this host the program says that it needs one.
    pub fn to(address: &str, passwords: &dyn Passwords) -> Option<Self> {
        let address = address.trim();
        let password = passwords.get(&host(address)?).unwrap_or_default();
        Some(Self {
            address: address.into(),
            password,
        })
    }

    pub fn tell(&self, command: &mut Command) {
        command.args(["--server", &self.address]);
        command.stdin(std::process::Stdio::piped());
    }

    /// Once it runs.
    pub async fn hand_over(&self, child: &mut Child) {
        if let Some(mut to) = child.stdin.take() {
            // (it may have ended already, and says why itself)
            let _ = to
                .write_all(format!("{}\n", self.password).as_bytes())
                .await;
        }
    }
}

/// Whether the program beside this one knows of servers: an older one takes no such words.
pub fn known(program: &Path) -> bool {
    let name = format!("{FETCHER}{}", std::env::consts::EXE_SUFFIX);
    program.with_file_name(name).is_file()
}
/// Whether what fetches from the server is of this commit of the viewer.
pub fn is_of(program: &Path, commit: &str) -> bool {
    let of = std::fs::read_to_string(program.with_file_name(FETCHER_OF));
    known(program) && of.is_ok_and(|c| c.trim() == commit)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct Kept(Mutex<HashMap<String, String>>);
    impl Passwords for Kept {
        fn get(&self, host: &str) -> Option<String> {
            self.0.lock().unwrap().get(host).cloned()
        }
        fn set(&self, host: &str, password: &str) -> Result<(), String> {
            let mut all = self.0.lock().unwrap();
            all.insert(host.into(), password.into());
            Ok(())
        }
    }

    #[test]
    fn only_a_host_that_can_prove_itself_gets_a_password() {
        assert_eq!(
            host("https://Files.example.org/x/"),
            Some("files.example.org".into())
        );
        assert_eq!(host(" https://a.b:8443 "), Some("a.b:8443".into()));
        for address in [
            "",
            "files.example.org",
            "http://files.example.org",
            "https://",
            "https:///x",
            "https://a.b@c.d",
            "https://a.b:x@c.d",
            "https://a.b?x",
        ] {
            assert_eq!(host(address), None, "{address}");
        }
    }

    #[test]
    fn another_address_never_gets_the_old_password() {
        let kept = Kept::default();
        kept.set("files.example.org", "a word").unwrap();
        let password = |address: &str| Access::to(address, &kept).map(|a| a.password);
        assert_eq!(
            password("https://files.example.org/one"),
            Some("a word".into())
        );
        // moved, mistyped, or another port of the same computer
        for address in [
            "https://other.example.org",
            "https://files.example.orq",
            "https://files.example.org:444",
        ] {
            assert_eq!(password(address), Some(String::new()), "{address}");
        }
        assert_eq!(
            (password(""), password("http://files.example.org")),
            (None, None)
        );
    }
}
