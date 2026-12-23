"""Render the Tail README artwork: python -m pip install Pillow PyMuPDF; python scripts/readme/tail.py.

Uses the fonts, editor screenshot, and Tail app icon in this checkout.
No network sources, synthetic UI, or external footage.
"""
from pathlib import Path
from math import floor, pi, sin, cos
from io import BytesIO
from PIL import Image, ImageDraw, ImageFont, ImageOps
import fitz

BASE = Path(__file__).resolve().parents[2]
DIR = BASE / 'assets/readme-tail'
DIR.mkdir(exist_ok=True)
FONTS = BASE / 'src/crates/concat-text/fonts'
BG, WINDOW, WHITE, LIME, SILVER, DIM = '#171a18','#202320','#F3F4EC','#D8FA46','#B8BDB3','#545A52'
ANTIALIAS = Image.Resampling.LANCZOS
HERO = 1120,352

def font(name, size):
    return ImageFont.truetype(str(FONTS / (name+'.ttf')),size)

def type_(d,x,y,s,f,color,space=0):
    # Tracking uses the original kerning pair; title is never re-measured per frame.
    if not space: d.text((x,y),s,font=f,anchor='ls',fill=color);return
    for i,c in enumerate(s):
        width=f.getlength(s[:i+1])-f.getlength(c)
        d.text((x+width+i*space,y),c,font=f,anchor='ls',fill=color)

def ease(t):
    t=min(1.,max(0.,t)); return t*t*(3-2*t)

def mask_logo(size):
    raw=(BASE/'assets/icons/confastcat.svg').read_text()
    import xml.etree.ElementTree as ET
    svg=ET.fromstring(raw); svg[:] = [c for c in svg if not c.tag.endswith('rect')]
    for c in svg.iter():
        if c.tag.endswith('path'): c.set('fill','#ffffff')
    with fitz.open(stream=ET.tostring(svg),filetype='svg') as doc:
        p=doc[0]; scale=size*2/p.rect.width
        pix=p.get_pixmap(matrix=fitz.Matrix(scale,scale),alpha=True)
        mask=Image.open(BytesIO(pix.tobytes('png'))).convert('RGBA').getchannel('A')
    return mask.resize((size,size),ANTIALIAS)

def hero():
    w,h=HERO
    bg=Image.new('RGB',(w,h),BG); d=ImageDraw.Draw(bg)
    bold=font('Inter-Bold',87); small=font('Inter-Regular',22); mono=font('GoogleSansCode-Variable',13)
    type_(d,46,58,'ВИДЕОРЕДАКТОР',font('Inter-Regular',13),SILVER,1.25)
    d.line((193,53,222,53),fill=DIM,width=1)
    type_(d,235,58,'WINDOWS / x64',mono,SILVER,.45)
    type_(d,39,193,'confastcat',bold,WHITE,-4.15)
    type_(d,46,235,'Смотри дубль. Отсекай хвост.',small,WHITE)
    # The rail at the foot of the wordmark is a timeline, not a feature claim.
    d.line((46,305,555,305),fill=DIM,width=1)
    for j in range(42):
        x=46+j*12; d.line((x,305,x,313 if not j%5 else 309),fill=DIM)
    frame=Image.new('RGB',(508,258),WINDOW); fd=ImageDraw.Draw(frame)
    # Optical registration marks, kept outside the silhouette.
    for x,dx in [(16,1),(492,-1)]:
        for y,dy in [(16,1),(242,-1)]:
            fd.line((x,y,x+12*dx,y),fill=DIM);fd.line((x,y,x,y+12*dy),fill=DIM)
    face=mask_logo(300); frame.paste(LIME,(104,-24,404,276),face)
    # A real editor detail (source: assets/editor-dark.png), not a screenshot of
    # an unreleased Windows build. The screenshot credit/link lives in README.
    src=Image.open(BASE/'assets/editor-dark.png').convert('RGB')
    src=src.crop((500,1365,1326,1785)).resize((508,258),ANTIALIAS)
    shot=Image.blend(ImageOps.colorize(ImageOps.grayscale(src),'#151916','#e8e9df'),src,.39)
    for j in range(4):
        x=16 if not j%2 else 492; dx=1 if not j%2 else -1; y=16 if j<2 else 242; dy=1 if j<2 else -1
        sd=ImageDraw.Draw(shot);sd.line((x,y,x+12*dx,y),fill=WHITE);sd.line((x,y,x,y+12*dy),fill=WHITE)
    # The counters identify tracks in the art, not app/OS telemetry.
    type_(d,596,45,'01',mono,SILVER,1)
    type_(d,636,45,'/',mono,DIM)
    type_(d,657,45,'02',mono,SILVER,1)
    type_(d,1017,45,'МОНТАЖ',font('Inter-Regular',13),SILVER,.55)
    frames=[]
    for i in range(100):
        t=i/100
        im=bg.copy(); dd=ImageDraw.Draw(im)
        mix=ease((t-.18)/.21)-ease((t-.63)/.21)
        k=round(508*mix); display=frame.copy()
        if k: display.paste(shot.crop((0,0,k,258)),(0,0))
        if 0<k<508: ImageDraw.Draw(display).line((k,0,k,257),fill=LIME,width=3)
        im.paste(display,(572,57)); x=46+round(502*mix)
        dd.polygon([(x-4,300),(x+4,300),(x,305)],fill=LIME)
        dd.line((x,305,x,314),fill=LIME,width=1)
        # Editing mark on the rail: two adjacent clips, one cut.
        dd.line((46,298,554,298),fill='#343934',width=2)
        dd.line((46,298,x,298),fill=LIME,width=2)
        frames.append(im)
    return frames

def feature(which):
    s=3; w,h=168,40; fs=[]
    for i in range(80):
        t=i/80; im=Image.new('RGB',(w*s,h*s),WINDOW); d=ImageDraw.Draw(im)
        def line(points,c,width=1):d.line([(int(x*s),int(y*s)) for x,y in points],fill=c,width=int(width*s))
        def rect(x0,y0,x1,y1,c):d.rectangle((round(x0*s),round(y0*s),round(x1*s)-1,round(y1*s)-1),fill=c)
        if which=='magnet':
            rest=1-ease((t-.08)/.21)+ease((t-.68)/.25); gap=22*rest
            rect(15,13,74,28,SILVER);rect(74+gap,13,133+gap,28,LIME)
            if gap<.15:
                for sign in (-1,1): line(((74,10 if sign<0 else 31),(74,6 if sign<0 else 35)),LIME)
            for xx in (23,31,39,47):rect(xx,23,xx+4,25,DIM)
            for xx in (82,90,98,106):rect(xx+gap,23,xx+4+gap,25,'#737E2E')
        else:
            trim=ease((t-.18)/.17)-ease((t-.67)/.19)
            rect(17,13,91,28,SILVER)
            end=150-56*trim
            if end>95:rect(94,13,end,28,'#656C61')
            for xx in range(25,82,8):rect(xx,23,xx+4,25,DIM)
            line(((92,9),(92,32)),LIME);d.polygon([(87*s,6*s),(97*s,6*s),(92*s,12*s)],fill=LIME)
        fs.append(im.resize((w*2,h*2),ANTIALIAS))
    return fs

def save(name,frames):
    # Use one palette across the loop; this avoids shimmer on stationary type.
    # GIF encoders combine still frames into a hold instead of writing duplicates.
    selected=frames[::max(1,len(frames)//8)]
    w,h=frames[0].size
    sw=min(w,430); sh=max(1,round(h*sw/w)); sample=Image.new('RGB',(sw,sh*len(selected)))
    for j,f in enumerate(selected):sample.paste(f.resize((sw,sh),ANTIALIAS),(0,j*sh))
    pal=sample.quantize(252,method=Image.Quantize.MEDIANCUT)
    # Reserve exact colors for sparse text, edge marks and the rest position.
    p=pal.getpalette(); p+=sum((list(bytes.fromhex(c[1:])) for c in (LIME,BG,WHITE,WINDOW)),[]); pal.putpalette(p[:768])
    q=[fr.quantize(palette=pal,dither=Image.Dither.NONE) for fr in frames]
    q[0].save(DIR/(name+'.gif'),save_all=True,append_images=q[1:],loop=0,duration=40,optimize=True,disposal=1)
    fr=frames[0] if name=='promo' else frames[len(frames)//2]
    fr.save(DIR/(name+'.png'),optimize=True)

if __name__=='__main__':
    save('promo',hero());save('magnet',feature('magnet'));save('trim',feature('trim'))
