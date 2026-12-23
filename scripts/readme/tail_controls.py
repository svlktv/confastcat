"""Build click targets and metadata tags for the Tail README (needs fontTools).
SVG title and README alt text remain readable without the outlined Inter glyphs.
Run from anywhere: python scripts/readme/tail_controls.py
"""
from pathlib import Path
from xml.sax.saxutils import escape
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

R=Path(__file__).resolve().parents[2]
O=R/'assets/readme-tail'; O.mkdir(exist_ok=True)
F=R/'src/crates/concat-text/fonts'
BG, LINE, LIME, CREAM, DIM='#202320','#50564f','#d8fa46','#f3f4ec','#bdc3b9'

def lettering(string,size,x,y,fill,fontfile='Inter-Bold.ttf'):
    font=TTFont(F/fontfile); glyphs=font.getGlyphSet(); cmap=font.getBestCmap(); scale=size/font['head'].unitsPerEm
    pen=SVGPathPen(glyphs,ntos=lambda v:f'{v:.2f}'.rstrip('0').rstrip('.'))
    for char in string:
        name=cmap[ord(char)]; glyph=glyphs[name]; glyph.draw(TransformPen(pen,(scale,0,0,-scale,x,y)));x+=glyph.width*scale
    return f'<path fill="{fill}" d="{pen.getCommands()}"/>',x

def svg(name,title,w,h,layers):
    (O/(name+'.svg')).write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-labelledby="title"><title id="title">{escape(title)}</title>'+''.join(layers)+'</svg>\n')

icons={
 'download':'<path d="M10 2v10m-4-4 4 4 4-4M2 13v4h16v-4"/>',
 'notes':'<path d="M4 2h10l3 3v12H4zM13 2v4h4M7 9h6M7 12.5h6"/>',
 'preview':'<path d="M5 6v8M6 13c6 0 9-2 9-7"/><circle cx="5" cy="4" r="2"/><circle cx="5" cy="16" r="2"/><circle cx="15" cy="4" r="2"/>'}
for name,title,width in [('download','Скачать для Windows',227),('notes','Что изменилось',185),('preview','Тестовые сборки',193)]:
    primary=name=='download'; ink=BG if primary else CREAM
    label,_=lettering(title,15,44,27,ink)
    icon=f'<g transform="translate(16 12)" fill="none" stroke="{ink if primary else LIME}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{icons[name]}</g>'
    svg(name,title,width,42,[f'<rect x=".5" y=".5" width="{width-1}" height="41" rx="8" fill="{LIME if primary else BG}" stroke="{LIME if primary else LINE}"/>',icon,label])
for name,key,val in [('badge-preview','ветка','0.2.15'),('badge-os','Windows','x64'),('badge-license','лицензия','AGPL-3.0+')]:
    keypath,end=lettering(key,11,8,15.2,DIM,'Inter-Regular.ttf'); divider=round(end)+8
    valuepath,end=lettering(val,11,divider+8,15.2,LIME if name=='badge-preview' else CREAM)
    w=round(end)+8
    svg(name,key+' · '+val,w,22,[f'<rect x=".5" y=".5" width="{w-1}" height="21" rx="4" fill="{BG}" stroke="{LINE}"/>',f'<path d="M{divider}.5 5v12" stroke="{LINE}"/>',keypath,valuepath])
