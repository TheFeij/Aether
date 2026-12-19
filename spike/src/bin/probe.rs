use rodio::Source;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::{Duration, Instant};

fn main() {
    let path = std::env::args().nth(1).expect("path arg");
    let path = Path::new(&path);
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::Accessor;
    match lofty::read_from_path(path) {
        Ok(tagged) => {
            let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
            match tag {
                Some(t) => {
                    let pictures = t.pictures();
                    println!(
                        "META title={:?} artist={:?} album={:?} pictures={}",
                        t.title(),
                        t.artist(),
                        t.album(),
                        pictures.len()
                    );
                    if let Some(p) = pictures.first() {
                        println!(
                            "PICTURE mime={:?} bytes={} type={:?}",
                            p.mime_type(),
                            p.data().len(),
                            p.pic_type()
                        );
                    }
                }
                None => println!("META no tag"),
            }
            println!("DURATION {:?}", tagged.properties().duration());
        }
        Err(e) => println!("META ERROR {e}"),
    }
    let sink = rodio::DeviceSinkBuilder::open_default_sink().expect("sink");
    let decoder =
        rodio::Decoder::try_from(BufReader::new(File::open(path).expect("open"))).expect("decode");
    let dur = decoder.total_duration();
    println!("DECODED duration={:?}", dur);
    let player = rodio::Player::connect_new(sink.mixer());
    player.set_volume(0.15);
    player.append(decoder);
    player.play();
    std::thread::sleep(Duration::from_millis(800));
    let pos1 = player.get_pos();
    let t = Instant::now();
    let seek_res = player.try_seek(Duration::from_secs(30));
    std::thread::sleep(Duration::from_millis(500));
    let pos2 = player.get_pos();
    println!(
        "PLAYBACK pos@0.8s={:.2}s seek(30s)={:?} pos_after={:.2}s seek_elapsed={:.3}s",
        pos1.as_secs_f64(),
        seek_res,
        pos2.as_secs_f64(),
        t.elapsed().as_secs_f64()
    );
    player.stop();
}
