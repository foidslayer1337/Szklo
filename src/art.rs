//! Original file icons, described as shapes on a 24 by 24 grid and drawn at any size.
const WHITE: u32 = 0xffffff;
fn sample(id: usize, x: f32, y: f32) -> u32 {
    let rect = |a: f32, b: f32, w: f32, h: f32, r: f32| {
        let u = x - x.clamp(a + r, a + w - r);
        let v = y - y.clamp(b + r, b + h - r);
        u * u + v * v <= r * r
    };
    let dot = |a: f32, b: f32, r: f32| (x - a) * (x - a) + (y - b) * (y - b) <= r * r;
    let line = |a: f32, b: f32, c: f32, d: f32, w: f32| {
        let u = c - a;
        let v = d - b;
        let t = (((x - a) * u + (y - b) * v) / (u * u + v * v)).clamp(0., 1.);
        dot(a + t * u, b + t * v, w / 2.)
    };
    let gradient = |top: u32, bottom: u32| {
        let channel = |shift: u32| {
            let a = ((top >> shift) & 255) as f32;
            let b = ((bottom >> shift) & 255) as f32;
            (a + (b - a) * y / 24.) as u32
        };
        channel(16) << 16 | channel(8) << 8 | channel(0)
    };
    match id {
        0 => {
            if rect(1., 7., 22., 14., 2.) {
                return gradient(0xffed9b, 0xffbf36);
            }
            if rect(1., 3., 9., 10., 2.) || rect(1., 5., 22., 10., 2.) {
                return 0xe59a25;
            }
        }
        1 => {
            if dot(19., 15., 1.) {
                return 0x72ffd6;
            }
            if rect(1., 12., 22., 7., 2.) {
                return 0x8592a4;
            }
            if rect(1., 5., 22., 11., 2.) {
                return gradient(0xfafcff, 0xaabbd1);
            }
        }
        2 => {
            if !rect(1., 2., 22., 20., 4.) {
                return 0;
            }
            if dot(7., 8., 2.2) {
                return 0xffe6a5;
            }
            if y > 11. + (x - 16.).abs() * 0.95 {
                return gradient(0xb9ffef, 0x33c6a4);
            }
            if y > 12. + (x - 7.).abs() {
                return 0x348b98;
            }
            return gradient(0x75caff, 0x4365cf);
        }
        3 => {
            if dot(8., 17., 3.7)
                || dot(17., 15., 3.7)
                || rect(10., 5., 1.7, 12., 0.5)
                || rect(19., 3., 1.7, 12., 0.5)
                || (x > 10. && x < 20.5 && (y + x * 0.22 - 7.5).abs() < 2.)
            {
                return gradient(0xffb5c6, 0xff427d);
            }
        }
        4 => {
            if rect(1., 3., 22., 18., 4.) {
                return if (9.0..17.0).contains(&x) && (y - 12.).abs() < (17. - x) * 0.66 {
                    WHITE
                } else {
                    gradient(0xc493ff, 0x6744dd)
                };
            }
        }
        5 => {
            if rect(9., 12., 6., 5., 1.) {
                return 0x8e4828;
            }
            if (3.0..12.).contains(&y)
                && (x - 12. - if y as u32 % 4 < 2 { 1. } else { -1. }).abs() < 1.25
            {
                return 0x754028;
            }
            if rect(2., 3., 20., 18., 3.) {
                return gradient(0xffdd85, 0xf38937);
            }
        }
        6 => {
            if dot(5., 6., 1.) || dot(8., 6., 1.) {
                return 0x36629c;
            }
            if rect(1., 3., 22., 6., 2.) {
                return 0xd3edff;
            }
            if rect(1., 4., 22., 17., 3.) {
                return gradient(0x90d6ff, 0x3363d4);
            }
        }
        7..=18 => {
            let paper = rect(4., 1., 16., 22., 2.) && x - y <= 10.;
            let fold = paper && x >= 12. && y <= 8.;
            let base = match id {
                7 => 0xe3ebf5,
                8 => 0xf04e52,
                9 => 0x3882ec,
                10 => 0x20ad76,
                11 => 0xf0783f,
                12 => 0x636f87,
                13 => 0xec9959,
                14 => 0x9a77ed,
                15 => 0x617898,
                16 => 0x25a6b0,
                17 => 0xe5b443,
                _ => 0xb9c6d9,
            };
            if fold {
                return 0xf3f7ff;
            }
            if paper {
                let ink = if id == 7 { 0x61738c } else { WHITE };
                let mark = match id {
                    7 => {
                        rect(7., 10., 10., 1.4, 0.5)
                            || rect(7., 13.5, 10., 1.4, 0.5)
                            || rect(7., 17., 7., 1.4, 0.5)
                    }
                    8 => {
                        line(7., 18., 11., 9., 1.8)
                            || line(11., 9., 17., 17., 1.8)
                            || line(7., 16., 17., 14., 1.6)
                    }
                    9 => {
                        line(6.7, 10., 9.2, 18., 1.9)
                            || line(9.2, 18., 12., 12., 1.9)
                            || line(12., 12., 14.8, 18., 1.9)
                            || line(14.8, 18., 17.3, 10., 1.9)
                    }
                    10 => line(8.5, 10., 15.5, 18., 2.2) || line(15.5, 10., 8.5, 18., 2.2),
                    11 => {
                        line(9., 18., 9., 10., 2.)
                            || (((9. ..=13.).contains(&x)
                                && ((y - 10.).abs() < 1. || (y - 15.).abs() < 1.))
                                || (x >= 13. && dot(13., 12.5, 3.5) && !dot(13., 12.5, 1.5)))
                    }
                    12..=14 => {
                        line(9.5, 10.5, 6.5, 14., 1.7)
                            || line(6.5, 14., 9.5, 17.5, 1.7)
                            || line(14.5, 10.5, 17.5, 14., 1.7)
                            || line(17.5, 14., 14.5, 17.5, 1.7)
                    }
                    15 => {
                        line(8., 18., 16., 10., 2.)
                            || rect(10., 9., 7., 2., 0.5)
                            || rect(15., 9., 2., 7., 0.5)
                    }
                    16 => {
                        rect(7., 10., 10., 2., 1.)
                            || rect(7., 13.5, 10., 2., 1.)
                            || rect(7., 17., 10., 2., 1.)
                    }
                    17 => {
                        line(7., 18., 11., 10., 1.8)
                            || line(11., 10., 15., 18., 1.8)
                            || line(9., 15., 13., 15., 1.5)
                    }
                    _ => false,
                };
                return if mark { ink } else { base };
            }
        }
        _ => (),
    }
    0
}
/// Premultiplied pixels. Four samples settle the even areas, edges take sixteen.
pub fn draw(id: usize, side: i32) -> Vec<u32> {
    let step = 6. / side as f32;
    let at = |x: i32, y: i32| {
        let coord = |p: i32| (p as f32 + 0.5) * step;
        sample(id, coord(x), coord(y))
    };
    let near = |a: u32, b: u32| {
        (a == 0) == (b == 0)
            && [0, 8, 16]
                .iter()
                .all(|s| (a >> s & 255).abs_diff(b >> s & 255) < 5)
    };
    let mut out = Vec::with_capacity((side * side) as usize);
    for y in 0..side {
        for x in 0..side {
            let quick = [(0, 0), (3, 0), (0, 3), (3, 3)].map(|(i, j)| at(4 * x + i, 4 * y + j));
            let mut sums = [0u32; 4];
            let mut add = |rgb: u32| {
                if rgb != 0 {
                    sums[0] += rgb & 255;
                    sums[1] += (rgb >> 8) & 255;
                    sums[2] += rgb >> 16;
                    sums[3] += 255;
                }
            };
            let count = if quick.iter().all(|c| near(*c, quick[0])) {
                quick.into_iter().for_each(&mut add);
                4
            } else {
                for n in 0..16 {
                    add(at(4 * x + n % 4, 4 * y + n / 4))
                }
                16
            };
            let [b, g, r, a] = sums.map(|v| (v + count / 2) / count);
            out.push(a << 24 | r << 16 | g << 8 | b);
        }
    }
    out
}
/// The icon for a lower-case file extension.
pub fn kind(ext: &str, folder: bool, drive: bool) -> usize {
    if drive {
        return 1;
    }
    if folder {
        return 0;
    }
    match ext {
        "jpg" | "jpeg" | "jxl" | "png" | "gif" | "webp" | "bmp" | "avif" | "heic" | "svg"
        | "ico" | "tif" | "tiff" | "psd" | "raw" => 2,
        "mp3" | "aac" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "wma" | "aiff" | "mid" => 3,
        "mp4" | "avi" | "mpeg" | "mov" | "mkv" | "webm" | "wmv" | "m4v" | "flv" => 4,
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" => 5,
        "exe" | "msi" | "msix" | "appx" | "com" | "scr" => 6,
        "txt" | "md" | "rtf" | "log" | "nfo" | "srt" => 7,
        "pdf" => 8,
        "doc" | "docx" | "docm" | "odt" => 9,
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" => 10,
        "ppt" | "pptx" | "odp" => 11,
        "c" | "cpp" | "h" | "cs" | "java" | "js" | "ts" | "go" | "py" | "ps1" | "bat" | "cmd"
        | "sh" | "lua" | "php" | "rb" | "swift" | "kt" => 12,
        "rs" | "html" | "htm" => 13,
        "css" | "scss" | "json" | "xml" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "vue"
        | "tsx" | "jsx" => 14,
        "lnk" | "url" => 15,
        "db" | "sqlite" | "sqlite3" | "sql" | "mdb" => 16,
        "otf" | "ttf" | "woff" | "woff2" => 17,
        _ => 18,
    }
}
