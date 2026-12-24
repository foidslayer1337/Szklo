use std::{
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn shell_worker_returns_transparent_icons_and_exits_on_eof() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_Szklo"))
        .arg("--icon-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(b"\x03\x00txt\x01\x00/").unwrap();
    drop(pipe);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout.len(), 8192);
    for image in output.stdout.as_chunks::<4096>().0 {
        assert!(image.iter().skip(3).step_by(4).any(|&a| a == 0));
        assert!(image.iter().skip(3).step_by(4).any(|&a| a > 200));
    }
}
