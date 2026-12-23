#!/usr/bin/env python3
"""Replay real Rust poster/strip/peaks/proxy eligibility on a bin of 35 MOV + 35 HEIC.
Usage: import_jobs.py BENCH_WORK MAIN_REPO REV (initialized by run.sh).
No cache, timeline, source viewer, media decodes or OS performance assumptions.
"""
from pathlib import Path
import subprocess as sp
import os, shlex, sys
here=Path(sys.argv[1]).resolve()
def source(repo, tag, file):
 return sp.check_output(['git','-C',str(repo),'show',f'{tag}:{file}'],text=True)
sroot='src/crates/concat/src/'
branch=Path(sys.argv[2]).resolve()
oldrepo=here/'sources'
versions=[(oldrepo,'upstream-v0.2.14'),(oldrepo,'fork-0.2.14.3'),(branch,sys.argv[3])]
binfiles=[source(repo,tag,sroot+'studio/bin.rs') for repo,tag in versions]
assert binfiles[0]==binfiles[1], 'upstream and predecessor have the same import policy source'
for repo,tag in versions[:2]:
 prefs=source(repo,tag,sroot+'prefs.rs')
 assert 'pub fn scrub_copies(&self) -> bool {\n        self.scrub_copies.unwrap_or(true)' in prefs
policy=source(branch,sys.argv[3],sroot+'studio/import_policy.rs')
common='''
#![allow(dead_code)]
use std::{collections::{HashMap,HashSet},num::NonZeroU32};
mod model {
    #[derive(PartialEq,Eq,Clone,Copy)]
    pub enum MediaKind { Video, Image, Audio }
    #[derive(PartialEq,Eq,Clone,Copy)]
    pub enum ColorSpace { Sdr, Hlg, Pq }
}
mod concat_media {pub type ColorRange = (); }
mod concat_export { pub fn engine_range(_: &()) -> Option<()> { None } }
mod doc_view {
    pub fn bin(doc: &crate::Doc) -> impl Iterator<Item=(&String,&crate::Media)> {
        doc.items.iter().map(|(id, media)| (id, media))
    }
}
#[derive(Clone,Copy)] struct Size { width:NonZeroU32,height:NonZeroU32 }
struct Media {path:String,kind:model::MediaKind,has_audio:bool,placeholder:bool, size:Option<Size>,range:Option<()>,color:model::ColorSpace}
struct Doc {items:Vec<(String,Media)>}
#[derive(Default)] struct MediaBin {thumbs:HashMap<String,()>}
struct Prefs { copies:bool }
impl Prefs {fn scrub_copies(&self)->bool { self.copies } }
struct Studio { art_pending:HashSet<String>, art_failed:HashSet<String>, strips:HashMap<String,()>, peaks:HashMap<String,()>, proxied:HashSet<String>, media:MediaBin, prefs:Prefs, doc:Doc }
impl Studio { fn doc(&self)->&Doc { &self.doc } }
struct MissingArt {poster:bool, strip:bool, peaks:bool}
fn art_key(id:&str,_:Option<u32>)->String {id.to_owned()}
fn strip_key(id:&str)->String {id.to_owned()}
fn poster_key(id:&str)->String {id.to_owned()}
'''
blocks=[common,'mod import_policy {',policy,'}']
for i,src in enumerate(binfiles):
 marker='    pub(super) fn missing_art('
 start=src.index(marker)
 end=src.index('\n    }',start)+len('\n    }')
 body=src[start:end].replace('pub(super) fn missing_art(',f'fn missing_art_{i}(')
 proxy_start=src.index('        type Unproxied')
 proxy_end=src.index('        for (id, path, width',proxy_start)
 proxy=src[proxy_start:proxy_end]
 extra = ', prepare_video' if i==2 else ''
 plan = ', plan: &import_policy::ImportPlan' if i==2 else ''
 blocks.extend(['impl Studio {',body,f'fn proxies_{i}(&self{plan})->usize{{',proxy,'unproxied.len() }','}'])
blocks.append('''
fn bench() {
 let make=|copies| Studio{
  art_pending: Default::default(), art_failed: Default::default(), strips:Default::default(), peaks:Default::default(), proxied:Default::default(), media:Default::default(), prefs:Prefs{copies},
  doc:Doc { items:(0..70).map(|i|{
   let video=i<35;
   let id=i.to_string();
   let path=format!("{i}.{}", if video{"mov"}else{"heic"});
   (id, Media{ path,kind:if video{model::MediaKind::Video}else{model::MediaKind::Image},has_audio:video,placeholder:false,
    size:Some(Size{width:1280.try_into().unwrap(),height:720.try_into().unwrap()}),range:None,color:model::ColorSpace::Sdr })
  }).collect() }
 };
 for (rev, used, light, copies) in [(0,0,false,true),(1,0,false,true),(2,0,true,true),(2,1,true,true),(2,35,true,true),(2,0,false,true),(0,0,false,false),(2,0,true,false)] {
  let studio=make(copies);
  let plan=import_policy::ImportPlan::new(studio.doc.items.len(),light,(0..used).map(|i|i.to_string()),None);
  let mut count=[0usize;4];
  for (id,file) in &studio.doc.items {
   let data=match rev{
    0=>studio.missing_art_0(id, &file.kind, file.has_audio),
    1=>studio.missing_art_1(id, &file.kind, file.has_audio),
    _=>studio.missing_art_2(id, &file.kind, file.has_audio, plan.prepare(id)),
   };
   count[0]+=usize::from(data.poster);
   count[1]+=usize::from(data.strip);
   count[2]+=usize::from(data.peaks);
  }
  count[3]=match rev{0=>studio.proxies_0(),1=>studio.proxies_1(),_=>studio.proxies_2(&plan)};
  let total:usize=count.iter().sum();
  let label=["upstream-v0.2.14","fork-0.2.14.3","current"][rev];
  println!("{label} warm=0 imported=70 used={used} light={light} proxy={copies} poster={} strip={} peaks={} transcode={} total={total}",count[0],count[1],count[2],count[3]);
  assert_eq!(count[0],70);
  let eligible=if rev<2 || !light {35}else{used};
  assert_eq!(count[1],eligible);
  assert_eq!(count[2],eligible);
  assert_eq!(count[3],if copies{eligible}else{0});
 }
}
fn main(){ bench(); }
''')
rust=here/'import_jobs.rs'; exe=here/'import_jobs'
rust.write_text('\n'.join(blocks))
sp.run(['rustc',*shlex.split(os.environ.get('RUSTFLAGS','')),'--edition=2024',str(rust),'-o',str(exe)],check=True)
sp.run([exe],check=True)
