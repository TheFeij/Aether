use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, Render, SharedString, Window, WindowBounds, WindowOptions, div, img,
    prelude::*, px, rgb, size,
};

struct SpikeApp {
    status: SharedString,
    meta_log: String,
    folder_log: String,
    cover_path: Arc<Path>,
}

fn read_meta(
    path: &Path,
) -> Result<(String, String, String, u32, Option<(String, usize)>), String> {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::Accessor;
    let tagged = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let (title, artist, album) = match tag {
        Some(t) => (
            t.title().map(|s| s.to_string()).unwrap_or_default(),
            t.artist().map(|s| s.to_string()).unwrap_or_default(),
            t.album().map(|s| s.to_string()).unwrap_or_default(),
        ),
        None => Default::default(),
    };
    let mut pic_info = None;
    if let Some(t) = tag {
        if let Some(p) = t.pictures().first() {
            let mime = p.mime_type().map(|m| m.to_string()).unwrap_or_default();
            pic_info = Some((mime, p.data().len()));
        }
    }
    let dur = tagged.properties().duration().as_secs();
    Ok((title, artist, album, dur as u32, pic_info))
}

fn audio_test() -> Result<String, String> {
    use rodio::Source;
    let sink =
        rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| format!("open sink: {e}"))?;
    let mut out = String::new();
    for name in ["tone_art.mp3", "tone_art.flac", "tone.mp3", "tone.flac"] {
        let path = PathBuf::from("/tmp/opencode/phase0-media").join(name);
        let file = File::open(&path).map_err(|e| format!("open {name}: {e}"))?;
        let decoder = rodio::Decoder::try_from(BufReader::new(file))
            .map_err(|e| format!("decode {name}: {e}"))?;
        let dur = decoder
            .total_duration()
            .ok_or_else(|| format!("no duration {name}"))?;
        let player = rodio::Player::connect_new(sink.mixer());
        player.set_volume(0.25);
        let t0 = Instant::now();
        player.append(decoder);
        player.play();
        std::thread::sleep(Duration::from_millis(700));
        let pos1 = player.get_pos();
        player
            .try_seek(Duration::from_secs_f64(3.0))
            .map_err(|e| format!("seek {name}: {e}"))?;
        std::thread::sleep(Duration::from_millis(350));
        let pos2 = player.get_pos();
        player.stop();
        out.push_str(&format!(
            "{name}: decoded OK, duration={:.2}s, pos@0.7s={:.2}s, pos-after-seek(3s)={:.2}s, elapsed={:.2}s\n",
            dur.as_secs_f64(), pos1.as_secs_f64(), pos2.as_secs_f64(), t0.elapsed().as_secs_f64()
        ));
        if pos1 < Duration::from_millis(250) || pos2 < Duration::from_millis(3200) {
            return Err(format!("{name}: position did not advance as expected"));
        }
    }
    Ok(out)
}

fn selftest() -> Result<(), String> {
    let mut log = String::new();
    for name in ["tone_art.mp3", "tone_art.flac", "tone.mp3", "tone.flac"] {
        let p = PathBuf::from("/tmp/opencode/phase0-media").join(name);
        match read_meta(&p) {
            Ok((t, a, al, d, pic)) => log.push_str(&format!(
                "META {name}: title={t:?} artist={a:?} album={al:?} dur={d}s pic={pic:?}\n"
            )),
            Err(e) => return Err(format!("metadata {name}: {e}")),
        }
    }
    let cover = Path::new("/tmp/opencode/phase0-media/cover.png");
    match image::open(cover) {
        Ok(im) => log.push_str(&format!(
            "IMAGE cover.png: {}x{} decoded\n",
            im.width(),
            im.height()
        )),
        Err(e) => return Err(format!("image: {e}")),
    }
    log.push_str(&audio_test()?);
    print!("{log}");
    Ok(())
}

impl Render for SpikeApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("spike-root")
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x0f1115))
            .text_color(rgb(0xe2e8f0))
            .p_6()
            .gap_4()
            .child(div().text_2xl().child("Aether Phase 0 Compatibility Spike"))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x10b981))
                    .child(self.status.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_6()
                    .items_start()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .id("pick-folder")
                                    .px_4()
                                    .py_2()
                                    .rounded_md()
                                    .bg(rgb(0x10b981))
                                    .text_color(rgb(0x0f1115))
                                    .cursor_pointer()
                                    .child("Open Songs Folder (rfd picker)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.folder_log = "picker opened...".into();
                                        cx.notify();
                                        cx.spawn(async move |this, cx| {
                                            let picked = cx
                                                .background_executor()
                                                .spawn(async move {
                                                    rfd::FileDialog::new()
                                                        .set_title("Choose music folder")
                                                        .pick_folder()
                                                })
                                                .await;
                                            this.update(cx, |this, cx| {
                                                this.folder_log = match picked {
                                                    Some(p) => format!("PICKED: {}", p.display()),
                                                    None => "PICKED: cancelled".into(),
                                                };
                                                cx.notify();
                                            })
                                            .ok();
                                        })
                                        .detach();
                                    })),
                            )
                            .child(div().text_sm().child(self.folder_log.clone()))
                            .child(div().text_sm().child("Local image render (cover.png):"))
                            .child(
                                img(self.cover_path.clone())
                                    .size(px(220.0))
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(rgb(0x2a2f3c)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .child(div().text_sm().child("Audio / metadata / image self-test:"))
                            .child(
                                div()
                                    .mt_2()
                                    .p_3()
                                    .rounded_md()
                                    .bg(rgb(0x181b22))
                                    .text_sm()
                                    .child(self.meta_log.clone()),
                            ),
                    ),
            )
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        match selftest() {
            Ok(()) => return,
            Err(e) => {
                eprintln!("SELFTEST FAILED: {e}");
                std::process::exit(1);
            }
        }
    }

    // Pre-run metadata/audio test so the GUI displays results.
    let mut log = String::new();
    let mut status = "all checks passed";
    for name in ["tone_art.mp3", "tone_art.flac", "tone.mp3", "tone.flac"] {
        let p = PathBuf::from("/tmp/opencode/phase0-media").join(name);
        match read_meta(&p) {
            Ok((t, a, al, d, pic)) => log.push_str(&format!(
                "{name}: title={t:?}, artist={a:?}, album={al:?}, duration={d}s, picture={pic:?}\n"
            )),
            Err(e) => {
                log.push_str(&format!("{name}: ERROR {e}\n"));
                status = "metadata failure";
            }
        }
    }
    log.push_str(&match audio_test() {
        Ok(s) => s,
        Err(e) => {
            status = "audio failure";
            format!("AUDIO ERROR: {e}\n")
        }
    });

    let cover_path: Arc<Path> = Arc::from(PathBuf::from("/tmp/opencode/phase0-media/cover.png"));
    let app = SpikeApp {
        status: status.into(),
        meta_log: log,
        folder_log: "not opened".into(),
        cover_path,
    };
    let _ = tracing_subscriber::fmt::try_init();
    gpui_platform::application().run(move |cx: &mut App| {
        cx.activate(true);
        let bounds = Bounds::centered(None, size(px(1100.0), px(700.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| cx.new(|_| app),
        )
        .detach_and_log_err(cx);
    });
}
