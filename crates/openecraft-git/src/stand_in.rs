//! Stands in for `gh` in the tests: records how it was called and gives the answers it was told, without a network.

use crate::pull_requests::Gh;
use std::path::PathBuf;

/// Each call gets a folder of its own. A `POST` puts the answers of `after` in place of those before.
const SCRIPT: &str = r#"#!/bin/sh
folder=$(dirname "$0")
n=0
while ! mkdir "$folder/call-$n" 2>/dev/null; do n=$((n+1)); done
for arg; do printf '%s\n' "$arg"; done > "$folder/call-$n/args"
[ "$1" != --version ] || exit 0
cat > "$folder/call-$n/input"
key=$(printf '%s %s' "$5" "$6" | tr -c 'A-Za-z0-9' '_')
if [ ! -f "$folder/$key" ]; then
  echo 'gh: Not Found (HTTP 404)' >&2
  exit 1
fi
cat "$folder/$key"
code=0
if [ -f "$folder/$key.fails" ]; then
  code=$(head -n 1 "$folder/$key.fails")
  tail -n +2 "$folder/$key.fails" >&2
fi
if [ "$5" = POST ] && [ -d "$folder/after" ]; then
  cp "$folder/after/"* "$folder/"
fi
exit "$code"
"#;

pub struct StandIn(PathBuf);

/// The arguments of a call and what came through standard input.
#[derive(Debug, PartialEq)]
pub struct Call {
    pub args: Vec<String>,
    pub input: String,
}

fn key(call: &str) -> String {
    call.bytes().map(|b| if b.is_ascii_alphanumeric() { b as char } else { '_' }).collect()
}

impl StandIn {
    /// One that keeps its files in the new folder `folder`.
    pub fn new(folder: PathBuf) -> StandIn {
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("gh.sh"), SCRIPT.replace("\r\n", "\n")).unwrap();
        StandIn(folder)
    }

    /// Run by the shell of git, which every system with git has.
    pub fn gh(&self) -> Gh {
        let script = self.0.join("gh.sh").display().to_string().replace('\\', "/");
        Gh::run_by("git".as_ref(), vec!["-c".into(), format!("alias.gh=!sh \"{script}\"").into(), "gh".into()])
    }

    /// One that is not on this computer.
    pub fn missing() -> Gh {
        Gh::run_by("no-such-program-gh".as_ref(), Vec::new())
    }

    /// What it answers to `call`, as `GET repos/a/b`.
    pub fn answer(&self, call: &str, text: &str) {
        std::fs::write(self.0.join(key(call)), text).unwrap();
    }

    /// It ends with `code` after `call` and says `said`.
    pub fn fail(&self, call: &str, code: i32, said: &str) {
        self.answer(call, "");
        std::fs::write(self.0.join(key(call) + ".fails"), format!("{code}\n{said}\n")).unwrap();
    }

    /// What it answers to `call` after the next `POST`.
    pub fn answer_after(&self, call: &str, text: &str) {
        std::fs::create_dir_all(self.0.join("after")).unwrap();
        std::fs::write(self.0.join("after").join(key(call)), text).unwrap();
    }

    /// The calls so far but those that ask for the version, in their order.
    pub fn calls(&self) -> Vec<Call> {
        let read = |n: usize, name: &str| std::fs::read_to_string(self.0.join(format!("call-{n}")).join(name));
        let all = (0..).map_while(|n| read(n, "args").ok().map(|args| (n, args))).filter(|(_, args)| args != "--version\n");
        all.map(|(n, args)| Call { args: args.lines().map(str::to_string).collect(), input: read(n, "input").unwrap_or_default() }).collect()
    }
}
