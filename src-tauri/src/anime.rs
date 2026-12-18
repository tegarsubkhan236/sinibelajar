//! Anime actors drawn by Google's image model (see `gemini`), used when the user has saved a
//! Gemini API key. Per actor, in `<workspace>/actors/<id>/`:
//! - `sheet.png`: a character sheet (front, side, back, faces), made from the actor's looks;
//! - `<ekspresi>.png` and `<ekspresi>-bicara.png` for each expression: the actor from the
//!   waist up, made from the sheet, with the mouth closed and open. The plain green
//!   background the model is asked for is cut away, so scenes can place the actor anywhere.
//!
//! Scenes place these pictures with the same `<Aktor id ekspresi arah/>` as a Claude drawing;
//! the renderer swaps the two mouths while the actor speaks.

use crate::gemini::{self, Reference};
use crate::model::Actor;
use std::path::{Path, PathBuf};
use std::process::Stdio;

pub const EXPRESSIONS: [&str; 5] = ["biasa", "senang", "kaget", "serius", "sedih"];
pub const SHEET: &str = "sheet.png";
/// One sheet, then a closed and an open mouth per expression.
pub const IMAGES_PER_ACTOR: usize = 1 + 2 * EXPRESSIONS.len();

fn expression_words(e: &str) -> &'static str {
    match e {
        "senang" => "happy, a warm open smile",
        "kaget" => "surprised, eyes wide, eyebrows raised",
        "serius" => "serious and focused, slight frown",
        "sedih" => "sad, eyebrows tilted up, eyes lowered",
        _ => "calm and friendly, relaxed neutral face",
    }
}

const ORIGINAL: &str = "Original character design: do not copy or resemble any existing anime, manga, \
cartoon or game character, and add no logos, text or watermarks.";

/// The character sheet: the reference every later picture of the actor is made from.
pub fn sheet_prompt(actor: &Actor) -> String {
    format!(
        "Create a character reference sheet in a modern Japanese TV anime style: clean confident line art, \
         flat cel shading with one shadow tone, vivid but natural colors, high quality like a current \
         broadcast anime. Character name: {name}. Appearance: {look}. Personality: {mind}. Show the same \
         character in a front view, a side view and a back view (full body, standing), plus a row of four \
         head shots (neutral, happy, surprised, serious). Plain white background, even lighting. {ORIGINAL}",
        name = actor.name,
        look = actor.appearance.replace('\n', " "),
        mind = if actor.personality.trim().is_empty() {
            "friendly"
        } else {
            actor.personality.trim()
        },
    )
}

/// One expression, made from the sheet, on a green background that is cut away afterwards.
pub fn pose_prompt(actor: &Actor, expression: &str) -> String {
    format!(
        "Using the attached character sheet, draw {name} from the waist up, body turned a little toward \
         the viewer's right, looking at someone to the right, mouth closed. Expression: {face}. Keep the \
         face, hair, colors and outfit exactly as on the sheet, in the same TV anime style. The whole \
         character fits inside the picture with some margin on the sides and top. Background: one flat \
         pure green color (#00FF00) with no shadow, no floor and nothing else; use no green on the \
         character. {ORIGINAL}",
        name = actor.name,
        face = expression_words(expression),
    )
}

/// The same picture with the mouth open, so the renderer can make the actor talk.
pub const MOUTH_PROMPT: &str = "Edit the attached picture: open the character's mouth as if in the middle \
of saying a word, a natural speaking mouth. Change nothing else at all: same pose, framing, size, position, \
face, hair, colors, line art and the same flat pure green (#00FF00) background.";

/// Where the pictures of one actor live (`<actors>/<id>/`).
pub fn pose_files(dir: &Path, expression: &str) -> (PathBuf, PathBuf) {
    (
        dir.join(format!("{expression}.png")),
        dir.join(format!("{expression}-bicara.png")),
    )
}

/// True when every picture the renderer needs is there.
pub fn complete(dir: &Path) -> bool {
    EXPRESSIONS.iter().all(|e| {
        let (closed, open) = pose_files(dir, e);
        closed.is_file() && open.is_file()
    })
}

/// Asks the image model: `(prompt, references, aspect ratio)` to image bytes.
pub type Generate<'a> = dyn FnMut(&str, &[Reference], &str) -> Result<Vec<u8>, String> + 'a;
/// Removes the green background: `(raw image, png out)`.
pub type Cut<'a> = dyn FnMut(&[u8], &Path) -> Result<(), String> + 'a;

/// Makes every picture of `actor` into `dir` (a new, empty folder).
/// `generate(prompt, refs, aspect)` asks the image model; `cut(raw, png_out)` removes the
/// green background; `progress(done, total)` follows along.
pub fn draw_with(
    actor: &Actor,
    dir: &Path,
    generate: &mut Generate,
    cut: &mut Cut,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Gagal membuat folder gambar: {e}"))?;
    let write = |path: &Path, bytes: &[u8]| {
        std::fs::write(path, bytes).map_err(|e| format!("Gagal menyimpan gambar: {e}"))
    };
    progress(0, IMAGES_PER_ACTOR);
    let sheet = generate(&sheet_prompt(actor), &[], "16:9")?;
    write(&dir.join(SHEET), &sheet)?;
    let mut done = 1;
    progress(done, IMAGES_PER_ACTOR);
    for e in EXPRESSIONS {
        let (closed_path, open_path) = pose_files(dir, e);
        let closed = generate(
            &pose_prompt(actor, e),
            &[Reference::png(sheet.clone())],
            "3:4",
        )?;
        let open = generate(MOUTH_PROMPT, &[Reference::png(closed.clone())], "3:4")?;
        cut(&closed, &closed_path)?;
        cut(&open, &open_path)?;
        done += 2;
        progress(done, IMAGES_PER_ACTOR);
    }
    Ok(())
}

/// Makes the plain background transparent: starting from the picture's edges, every
/// connected pixel close to the background color (read from the border) is cleared, so a
/// green button inside the character stays. Green fringes along the cut are toned down.
/// `rgba` is `width * height * 4` bytes.
pub fn remove_background(rgba: &mut [u8], width: usize, height: usize) {
    if width == 0 || height == 0 || rgba.len() < width * height * 4 {
        return;
    }
    let px = |i: usize, rgba: &[u8]| {
        [
            rgba[i * 4] as i32,
            rgba[i * 4 + 1] as i32,
            rgba[i * 4 + 2] as i32,
        ]
    };
    let mut border: Vec<usize> = Vec::new();
    for x in 0..width {
        border.push(x);
        border.push((height - 1) * width + x);
    }
    for y in 0..height {
        border.push(y * width);
        border.push(y * width + width - 1);
    }
    // The background color: the median of the border, channel by channel.
    let mut channels = [Vec::new(), Vec::new(), Vec::new()];
    for &i in &border {
        let p = px(i, rgba);
        for c in 0..3 {
            channels[c].push(p[c]);
        }
    }
    let bg: Vec<i32> = channels
        .iter_mut()
        .map(|v| {
            v.sort_unstable();
            v[v.len() / 2]
        })
        .collect();
    let close = |p: [i32; 3]| {
        let d = (p[0] - bg[0]).pow(2) + (p[1] - bg[1]).pow(2) + (p[2] - bg[2]).pow(2);
        d < 110 * 110
    };
    let mut cleared = vec![false; width * height];
    let mut stack: Vec<usize> = border.into_iter().filter(|&i| close(px(i, rgba))).collect();
    while let Some(i) = stack.pop() {
        if cleared[i] || !close(px(i, rgba)) {
            continue;
        }
        cleared[i] = true;
        let (x, y) = (i % width, i / width);
        if x > 0 {
            stack.push(i - 1);
        }
        if x + 1 < width {
            stack.push(i + 1);
        }
        if y > 0 {
            stack.push(i - width);
        }
        if y + 1 < height {
            stack.push(i + width);
        }
    }
    // Which channel the background leans to (green for #00FF00), for the fringe.
    let lean = (0..3).max_by_key(|&c| bg[c]).unwrap_or(1);
    for i in 0..width * height {
        if cleared[i] {
            rgba[i * 4 + 3] = 0;
            continue;
        }
        let (x, y) = (i % width, i / width);
        let near = (y.saturating_sub(2)..=(y + 2).min(height - 1)).any(|yy| {
            (x.saturating_sub(2)..=(x + 2).min(width - 1)).any(|xx| cleared[yy * width + xx])
        });
        if near {
            let p = px(i, rgba);
            let others: Vec<i32> = (0..3).filter(|&c| c != lean).map(|c| p[c]).collect();
            let cap = others.iter().copied().max().unwrap_or(0);
            if p[lean] > cap {
                rgba[i * 4 + lean] = cap as u8;
            }
        }
    }
}

/// Decodes any picture with ffmpeg, cuts its background and writes a PNG with transparency.
pub fn cut_background(raw: &[u8], out: &Path) -> Result<(), String> {
    let tmp = out.with_extension("src");
    std::fs::write(&tmp, raw).map_err(|e| format!("Gagal menyimpan gambar: {e}"))?;
    let result = (|| {
        let size = crate::process::output_of_args(
            "ffprobe",
            &[
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height",
                "-of",
                "csv=p=0:s=x",
                &tmp.to_string_lossy(),
            ],
        )
        .ok_or("ffprobe tidak bisa membaca gambar dari Gemini")?;
        let (w, h) = size
            .trim()
            .split_once('x')
            .and_then(|(w, h)| Some((w.parse::<usize>().ok()?, h.parse::<usize>().ok()?)))
            .ok_or("Ukuran gambar dari Gemini tidak terbaca")?;
        let decoded = crate::process::command("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&tmp)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Gagal menjalankan ffmpeg: {e}"))?;
        let mut rgba = decoded.stdout;
        if !decoded.status.success() || rgba.len() != w * h * 4 {
            return Err("ffmpeg gagal membaca gambar dari Gemini".to_string());
        }
        remove_background(&mut rgba, w, h);
        let mut child = crate::process::command("ffmpeg")
            .args([
                "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s",
            ])
            .arg(format!("{w}x{h}"))
            .args(["-i", "-", "-frames:v", "1"])
            .arg(out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Gagal menjalankan ffmpeg: {e}"))?;
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().ok_or("ffmpeg tidak menerima gambar")?;
            stdin
                .write_all(&rgba)
                .map_err(|e| format!("Gagal mengirim gambar ke ffmpeg: {e}"))?;
        }
        let status = child.wait().map_err(|e| format!("ffmpeg berhenti: {e}"))?;
        if !status.success() || !out.is_file() {
            return Err("ffmpeg gagal menyimpan gambar tanpa latar".to_string());
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    result
}

/// Draws `actor` for real with Gemini into `dir`.
pub fn draw(
    key: &str,
    model: &str,
    actor: &Actor,
    dir: &Path,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    draw_with(
        actor,
        dir,
        &mut |prompt, refs, aspect| {
            if cancel.load(Ordering::SeqCst) {
                return Err("Dibatalkan".to_string());
            }
            gemini::generate(key, model, prompt, refs, aspect)
        },
        &mut |raw, out| cut_background(raw, out),
        progress,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor() -> Actor {
        Actor {
            id: "raka".into(),
            name: "Raka".into(),
            appearance: "kacamata bulat,\njas lab putih".into(),
            personality: String::new(),
            voice_id: String::new(),
            voice_title: String::new(),
        }
    }

    #[test]
    fn prompts_carry_the_looks_and_ask_for_an_original_tv_anime_character() {
        let sheet = sheet_prompt(&actor());
        assert!(sheet.contains("Raka") && sheet.contains("kacamata bulat, jas lab putih"));
        assert!(sheet.contains("TV anime") && sheet.contains("do not copy"));
        let pose = pose_prompt(&actor(), "kaget");
        assert!(
            pose.contains("surprised")
                && pose.contains("#00FF00")
                && pose.contains("viewer's right")
        );
    }

    #[test]
    fn draw_with_makes_a_sheet_then_two_mouths_per_expression_from_it() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("raka");
        let mut calls: Vec<(String, usize, String)> = Vec::new();
        let mut steps = Vec::new();
        draw_with(
            &actor(),
            &target,
            &mut |prompt, refs, aspect| {
                calls.push((
                    prompt.chars().take(12).collect(),
                    refs.len(),
                    aspect.to_string(),
                ));
                Ok(vec![calls.len() as u8])
            },
            &mut |raw, out| std::fs::write(out, raw).map_err(|e| e.to_string()),
            &mut |done, total| steps.push((done, total)),
        )
        .unwrap();
        assert_eq!(calls.len(), IMAGES_PER_ACTOR);
        assert_eq!(calls[0].1, 0, "the sheet is made from words only");
        assert_eq!(calls[0].2, "16:9");
        assert!(calls[1..].iter().all(|c| c.1 == 1 && c.2 == "3:4"));
        assert_eq!(std::fs::read(target.join(SHEET)).unwrap(), vec![1]);
        assert!(complete(&target));
        let (closed, open) = pose_files(&target, "biasa");
        assert_eq!(std::fs::read(closed).unwrap(), vec![2]);
        assert_eq!(std::fs::read(open).unwrap(), vec![3]);
        assert_eq!(steps.last(), Some(&(IMAGES_PER_ACTOR, IMAGES_PER_ACTOR)));
    }

    #[test]
    fn a_failed_picture_stops_the_drawing() {
        let dir = tempfile::tempdir().unwrap();
        let mut n = 0;
        let err = draw_with(
            &actor(),
            dir.path(),
            &mut |_, _, _| {
                n += 1;
                if n == 3 {
                    Err("kuota habis".into())
                } else {
                    Ok(vec![0])
                }
            },
            &mut |raw, out| std::fs::write(out, raw).map_err(|e| e.to_string()),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err, "kuota habis");
        assert!(!complete(dir.path()));
    }

    /// 6x6 green picture with a 2x2 red figure in the middle, one green pixel inside it
    /// (enclosed), and a greenish fringe pixel next to the figure.
    #[test]
    fn the_background_is_cut_from_the_edges_and_inner_green_stays() {
        let (w, h) = (6usize, 6usize);
        let mut rgba = Vec::new();
        for _ in 0..w * h {
            rgba.extend_from_slice(&[0, 250, 5, 255]);
        }
        let set = |rgba: &mut Vec<u8>, x: usize, y: usize, p: [u8; 4]| {
            let i = (y * w + x) * 4;
            rgba[i..i + 4].copy_from_slice(&p);
        };
        // A ring of red around (2,2) with a green hole that does not touch the background.
        for (x, y) in [
            (1, 1),
            (2, 1),
            (3, 1),
            (1, 2),
            (3, 2),
            (1, 3),
            (2, 3),
            (3, 3),
        ] {
            set(&mut rgba, x, y, [200, 30, 30, 255]);
        }
        set(&mut rgba, 2, 2, [0, 250, 5, 255]);
        // A fringe pixel: red-ish but leaning green, touching the background.
        set(&mut rgba, 4, 2, [120, 160, 40, 255]);
        remove_background(&mut rgba, w, h);
        let alpha = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(5, 5), 0);
        assert_eq!(alpha(1, 1), 255);
        assert_eq!(alpha(2, 2), 255, "enclosed green is part of the character");
        assert_eq!(alpha(4, 2), 255);
        let fringe_green = rgba[(2 * w + 4) * 4 + 1];
        assert!(
            fringe_green <= 120,
            "the green fringe is toned down, got {fringe_green}"
        );
    }

    #[test]
    fn empty_or_short_buffers_are_left_alone() {
        let mut none: Vec<u8> = Vec::new();
        remove_background(&mut none, 0, 0);
        let mut short = vec![0u8; 8];
        remove_background(&mut short, 4, 4);
        assert_eq!(short, vec![0u8; 8]);
    }
}
