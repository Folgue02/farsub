//! Starting helper programs (language servers, installers, compilers, git).

use std::process::Command;

/// On Windows FarSub is a windowed app, and every console program it starts gets a
/// console window of its own unless told not to: a terminal popping up for each language
/// server, install step or compile. This keeps them hidden; elsewhere it does nothing.
pub fn hidden(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Start a program that carries on by itself (a file manager, another FarSub window)
/// and collect its exit in the background: a child never waited for stays in the process
/// table as a zombie until FarSub quits. Returns its process id.
pub fn spawn_and_forget(c: &mut Command) -> std::io::Result<u32> {
    let mut child = c.spawn()?;
    let pid = child.id();
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    /// A finished program is reaped: its process-table entry goes away.
    #[test]
    fn spawned_programs_are_reaped() {
        let pid = super::spawn_and_forget(&mut super::Command::new("true")).unwrap();
        let entry = std::path::PathBuf::from(format!("/proc/{pid}"));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while entry.exists() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(
            !entry.exists(),
            "pid {pid} still in the process table (a zombie)"
        );
    }
}
