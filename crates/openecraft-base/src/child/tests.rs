use super::*;

fn shell(windows: &str, unix: &str) -> Command {
    if cfg!(windows) {
        // Word by word: cmd does not read the quotes of one argument.
        let mut command = Command::new("cmd");
        command.arg("/C").args(windows.split(' '));
        return command;
    }
    let mut command = Command::new("sh");
    command.args(["-c", unix]);
    command
}

#[test]
fn a_program_gives_its_output_and_its_exit_code() {
    let mut command = shell("echo out& echo err 1>&2& exit 3", "echo out; echo err >&2; exit 3");
    let out = output(&mut command, Instant::now() + Duration::from_secs(60)).unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert_eq!((String::from_utf8_lossy(&out.stdout).trim(), String::from_utf8_lossy(&out.stderr).trim()), ("out", "err"));
}

/// The program started by the one that ran out of time would write the file a few seconds later.
#[test]
fn a_program_out_of_time_is_stopped_with_the_one_it_started() {
    let dir = std::env::temp_dir().join(format!("openecraft-child-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("inner.cmd"), "@echo x>started\r\n@ping -n 4 127.0.0.1 >nul\r\n@echo x>ended\r\n").unwrap();
    let run = |until: Duration| {
        let mut command = shell("cmd /C .\\inner.cmd", "sh -c 'echo x > started; sleep 3; echo x > ended'; true");
        output(command.current_dir(&dir), Instant::now() + until)
    };
    let begun = Instant::now();
    assert_eq!(run(Duration::from_millis(1500)).unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert!(begun.elapsed() < crate::timing::limit(Duration::from_secs(3)));
    assert!(dir.join("started").exists());
    std::thread::sleep(Duration::from_secs(4));
    assert!(!dir.join("ended").exists(), "the inner program went on");
    // With time enough it ends by itself.
    assert!(run(Duration::from_secs(60)).unwrap().status.success() && dir.join("ended").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
