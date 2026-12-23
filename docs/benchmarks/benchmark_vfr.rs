use concat_core::time::Rational;
use concat_media::{FrameRequest, ReaderPool};
use concat_host::proxy;
use std::path::Path;
#[test]
fn same_source_proxy_playback_and_seek() {
 let source = concat!(env!("CARGO_MANIFEST_DIR"),"/../concat-media/fixtures/vfr-still-screen.mp4");
 let tag=std::env::var("BENCH_TAG").expect("tag");
 let target=Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../../{tag}.mp4"));
 proxy::write(source, &target,(32,32),None).expect("writes");
 let report=concat_media::probe(&target).unwrap();
 let video=report.require_video().unwrap();
 println!("META {tag} duration={:?} cadence={:?} pictures={} tenth={:?}",report.duration,video.cadence,video.keyframes.len(),video.keyframes[9]);
 assert_eq!(report.duration.unwrap(), Rational::new(23,10));
 assert_eq!(video.keyframes.len(), 18);
 let pool=ReaderPool::new(64<<20,4);
 pool.adopt_proxy(Path::new(source),target.clone());
 let compare=|pool: &ReaderPool,index: i64| {
    let time=Rational::new(index,30);
    let req=FrameRequest::new(source,time,32,32);
    let still=pool.frame(&req).expect("read source");
    let moving=pool.frame(&req.from_proxy(true)).expect("read proxy");
    assert_eq!(still.pixels()[0]>200, index<60, "source at {time}");
    if [35,45,59,60].contains(&index) {println!("COMPARE {tag} time={time} directly={} proxy={}",still.pixels()[0],moving.pixels()[0]);}
    (still.pixels()[0]>200)!=(moving.pixels()[0]>200)
 };
 let playback: Vec<_>=(0..69).filter(|&i| compare(&pool,i)).collect();
 let mut cold=Vec::new();
 for i in [45,60,59,68,0] {
    let fresh=ReaderPool::new(64<<20,4);
    fresh.adopt_proxy(Path::new(source),target.clone());
    if compare(&fresh,i) {cold.push(i);}
    assert_eq!(fresh.proxy_of(Path::new(source)),Some(target.clone()));
 }
 let (want_frames,want_seek,want_transition)=if tag=="current" {(0,0,Rational::from_int(2))} else {(25,2,Rational::new(23,20))};
 println!("BENCH {tag} playback_mismatch={}/69 cold_seek_mismatch={}/5",playback.len(),cold.len());
 assert_eq!(video.keyframes[9],want_transition);
 assert_eq!(playback.len(),want_frames);
 assert_eq!(cold.len(),want_seek);
 assert_eq!(pool.proxy_of(Path::new(source)),Some(target.clone()));
}
