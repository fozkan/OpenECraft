//! What the tests of the crate share.

use crate::signature::SecretKey;
use std::path::PathBuf;

pub struct Temp(pub PathBuf);

impl Temp {
    /// A plugin in a new folder.
    pub fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("openecraft-trust-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        let tmp = Temp(dir);
        tmp.write("plugin.json", r#"{ "id": "notes", "name": "Notes", "version": "1.0", "author": "ACME", "run": ["openecraft-no-such-program"] }"#);
        tmp.write("lib/main.txt", "one");
        tmp
    }

    pub fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A key of the tests, made of a number.
pub fn test_key(n: u8) -> SecretKey {
    SecretKey::new([n; 32])
}
