//! The helper process that asks Windows for icons and thumbnails.
use std::{
    io::Write,
    process::{Command, Stdio},
};
/// kind, side, length in bytes, UTF-16 text
fn request(kind: u8, side: u16, text: &str) -> Vec<u8> {
    let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = vec![kind];
    out.extend(side.to_le_bytes());
    out.extend((text.len() as u32).to_le_bytes());
    out.extend(text);
    out
}
#[test]
fn worker_returns_transparent_icons_and_exits_on_eof() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_Szklo"))
        .arg("--icon-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(&request(0, 32, "txt")).unwrap();
    pipe.write_all(&request(1, 96, r"C:\nie ma takiego pliku.png"))
        .unwrap();
    pipe.write_all(&request(0, 32, "/")).unwrap();
    drop(pipe);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let mut data = output.stdout.as_slice();
    for some in [true, false, true] {
        let (head, rest) = data.split_at(4);
        let side = |n: usize| u16::from_le_bytes([head[n], head[n + 1]]) as usize;
        let (w, h) = (side(0), side(2));
        assert_eq!((w, h), if some { (32, 32) } else { (0, 0) });
        let (image, rest) = rest.split_at(w * h * 4);
        data = rest;
        if some {
            assert!(image.iter().skip(3).step_by(4).any(|&a| a == 0));
            assert!(image.iter().skip(3).step_by(4).any(|&a| a > 200));
            // Premultiplied: no channel is brighter than its opacity.
            assert!(image
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3].iter().all(|c| *c <= p[3])));
        }
    }
    assert!(data.is_empty());
}
