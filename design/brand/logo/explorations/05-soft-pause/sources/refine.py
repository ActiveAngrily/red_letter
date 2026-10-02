"""Soft Pause: actual Newsreader outlines; two drawn shoulder contours, no clips.

Coordinates use a 100-unit em, baseline y=0. The native stem and all ordinary
letters are unchanged. De Casteljau subdivision preserves the font curves.
"""
from functools import lru_cache
from html import escape
from pathlib import Path
from xml.etree import ElementTree as ET
import base64
import hashlib
import io
import json
import math
import re
import subprocess
import sys
from zipfile import ZipFile, ZIP_DEFLATED

from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.qu2cuPen import Qu2CuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.boundsPen import BoundsPen
import draw
from draw import INK, CORAL, BLUSH, CRIMSON, PAPER, label, font, kerning
ET.register_namespace('', 'http://www.w3.org/2000/svg')

ROOT = Path(__file__).resolve().parents[1]
LINE = '#D8D4CE'
GRAY = '#716C70'


def mix(a, b, t):
    return tuple(x+(y-x)*t for x, y in zip(a, b))


def split(c, t):
    p, a, b, q = c
    pa, ab, bq = mix(p,a,t), mix(a,b,t), mix(b,q,t)
    pab, abq = mix(pa,ab,t), mix(ab,bq,t)
    at = mix(pab,abq,t)
    return (p,pa,pab,at), (at,abq,bq,q)


def at_x(c, x):
    lo, hi = 0., 1.
    increasing = c[-1][0] > c[0][0]
    for _ in range(48):
        t = (lo+hi)/2
        left, right = split(c,t)
        if (left[-1][0] < x) == increasing: lo=t
        else: hi=t
    return split(c,(lo+hi)/2)


@lru_cache(maxsize=None)
def contours(char, weight, opsz):
    f = font('Newsreader',weight,opsz)
    gs=f.getGlyphSet()
    pen=RecordingPen()
    gs[f.getBestCmap()[ord(char)]].draw(TransformPen(
        Qu2CuPen(pen,max_err=.00001,all_cubic=True),(.05,0,0,-.05,0,0)))
    result=[]
    for op, points in pen.value:
        if op=='moveTo': current=[];result.append(current);start=last=points[0]
        elif op=='curveTo': current.append((last,*points));last=points[-1]
        elif op=='lineTo': current.append((last,points[0]));last=points[0]
        elif op=='closePath' and last!=start: current.append((last,start))
    return tuple(tuple(c) for c in result)


def path(contour):
    p=SVGPathPen(None)
    p.moveTo(contour[0][0])
    for segment in contour:
        if len(segment)==4:p.curveTo(*segment[1:])
        else:p.lineTo(segment[-1])
    p.closePath()
    return p.getCommands()


def boundary(c, upper_x, lower_x):
    # r shoulder has a monotone upper return and a monotone lower return.
    upper=next(i for i,s in enumerate(c) if s[-1][0]>s[0][0] and s[0][0]<=upper_x<=s[-1][0])
    lower=next(i for i,s in enumerate(c) if s[-1][0]<s[0][0] and s[-1][0]<=lower_x<=s[0][0])
    u0,u1=at_x(c[upper],upper_x)
    l0,l1=at_x(c[lower],lower_x)
    return upper,lower,u0,u1,l0,l1


def cap(p, q, tangent_p, tangent_q, handle):
    def offset(point, toward, distance):
        dx,dy=toward[0]-point[0],toward[1]-point[1]
        length=(dx*dx+dy*dy)**.5
        return point[0]+dx/length*distance,point[1]+dy/length*distance
    return p,offset(p,tangent_p,handle),offset(q,tangent_q,handle),q


def paused_r(weight=610,opsz=20,top=29.3,bottom=29.3,gap=2.7,handle=0.):
    shoulder,stem=contours('r',weight,opsz)
    ui,li,u0,u1,l0,l1=boundary(shoulder,top,bottom)
    body=list(shoulder[li+1:ui])
    body=[l1]+body+[u0]
    if handle:
        body.append(cap(u0[-1],l1[0],mix(u0[-1],u0[-2],-1),mix(l1[0],l1[1],-1),handle))
    else:body.append((u0[-1],l1[0]))
    ui,li,u0,u1,l0,l1=boundary(shoulder,top+gap,bottom+gap)
    tip=[u1]+list(shoulder[ui+1:])+list(shoulder[:li])+[l0]
    if handle:
        tip.append(cap(l0[-1],u1[0],mix(l0[-1],l0[-2],-1),mix(u1[0],u1[1],-1),handle))
    else:tip.append((l0[-1],u1[0]))
    return path(stem)+path(body),path(tip)


def glyph(char,weight,opsz):
    return ''.join(path(c) for c in contours(char,weight,opsz))


def positions(weight,opsz,adjust=None):
    adjust=adjust or {}
    f=font('Newsreader',weight,opsz); cmap=f.getBestCmap();text='red letter';x=0.;result=[]
    for i,ch in enumerate(text):
        result.append(x)
        x+=f['hmtx'][cmap[ord(ch)]][0]/20
        if i<len(text)-1:x+=kerning(f,cmap[ord(ch)],cmap[ord(text[i+1])])/20+adjust.get(text[i:i+2],0.)
    return result,x


def word(cfg,theme='mono'):
    fg=BLUSH if theme=='dark' else INK;accent=fg if theme=='mono' else CORAL
    body,tip=paused_r(**{k:cfg[k] for k in ('weight','opsz','top','bottom','gap','handle')})
    result=f'<g id="initial"><path id="r-body" fill="{fg}" d="{body}"/><path id="r-terminal" fill="{accent}" d="{tip}"/></g>'
    xs,advance=positions(cfg['weight'],cfg['opsz'],cfg.get('spacing'))
    for i,ch in enumerate('red letter'):
        if i==0 or ch==' ':continue
        result+=f'<path id="letter-{i}-{ch}" fill="{fg}" transform="translate({xs[i]:.5f} 0)" d="{glyph(ch,cfg["weight"],cfg["opsz"])}"/>'
    return result,advance


def bounds(cfg):
    xs,adv=positions(cfg['weight'],cfg['opsz'],cfg.get('spacing'))
    f=font('Newsreader',cfg['weight'],cfg['opsz']);gs=f.getGlyphSet();box=[]
    for i,ch in enumerate('red letter'):
        if ch==' ':continue
        p=BoundsPen(gs);gs[f.getBestCmap()[ord(ch)]].draw(p);a,b,c,d=p.bounds
        box.append((a/20+xs[i],-d/20,c/20+xs[i],-b/20))
    return min(b[0] for b in box),min(b[1] for b in box),max(b[2] for b in box),max(b[3] for b in box)


def svg(body,width,height,title='Soft Pause refinement'):
    return document(body,(0,0,width,height),title)


def document(body,box,title):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{" ".join(f"{v:.5f}" for v in box)}" role="img" aria-label="{escape(title)}"><title>{escape(title)}</title>{body}</svg>'


def save_word(cfg,name):
    l,t,r,b=bounds(cfg);pad=1.
    for theme in ('mono','light','dark'):
        content,_=word(cfg,theme)
        (ROOT/name.parent).mkdir(parents=True,exist_ok=True)
        (ROOT/f'{name}-{theme}.svg').write_text(document(content,(l-pad,t-pad,r-l+2*pad,b-t+2*pad),'red letter — '+cfg['name']+' / '+theme))


def rect(x,y,w,h,fill,rx=0,stroke=None):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}"'+(f' stroke="{stroke}"' if stroke else '')+'/>'


def embed(file,x,y,width,height=None):
    tree=ET.parse(ROOT/file).getroot();box=list(map(float,tree.get('viewBox').split()))
    height=height if height is not None else width*box[3]/box[2]
    for e in tree.iter():e.tag=e.tag.removeprefix(draw.NS)
    prefix='p'+str(abs(hash((str(file),x,y,width))))
    ids={e.get('id'):prefix+'-'+e.get('id') for e in tree.iter() if e.get('id')}
    for e in tree.iter():
        for k,v in list(e.attrib.items()):
            if k=='id':e.set(k,ids[v])
            else:
                for old,new in ids.items():v=v.replace(f'url(#{old})',f'url(#{new})')
                e.set(k,v)
    inner=''.join(ET.tostring(c,encoding='unicode') for c in tree if c.tag not in ('title','desc'))
    return f'<svg x="{x}" y="{y}" width="{width}" height="{height}" viewBox="{tree.get("viewBox")}">{inner}</svg>'


def line(text,x,y,size=13,color=INK,weight=450):
    return label(text,x,y,size,color,weight=weight)


def title(k,question,w,h):
    return [rect(0,0,w,h,PAPER),line('SOFT PAUSE / '+k.upper(),40,40,12,CRIMSON,650),
            label(question,38,94,34,family='Newsreader',weight=550)]


BASE=dict(name='Original cut',weight=610,opsz=20,top=29.3,bottom=29.3,gap=2.7,handle=0,
          spacing={'ed':-.3,'et':-.35,'tt':-.45,'te':-.25,'r ':-.5,'d ':-1.})
CUTS=[dict(BASE,name='A / Narrow vertical',gap=1.9),
      dict(BASE,name='B / Curved oblique',top=29.0,bottom=27.8,gap=2.65,handle=.6),
      dict(BASE,name='C / Shoulder-led',top=27.0,bottom=26.1,gap=2.5,handle=.6)]


def pass1():
    w,h=1200,1100;parts=title('01 / diagnosis','What is actually in the saved artwork?',w,h)
    parts+=[line('SAVED WORDMARK / ONE COLOR',40,141,11),embed('originals/02-mono.svg',70,166,1020,210),
            line('FIRST r + e / SAVED PATHS AND CLIPS',40,417,11)]
    tree=ET.parse(ROOT/'originals/02-mono.svg').getroot()
    body=''.join(ET.tostring(c,encoding='unicode') for c in list(tree)[1:5])
    # Include the original e positioned by its saved transform; crop only this study.
    body+=ET.tostring(list(tree)[5],encoding='unicode')
    (ROOT/'iterations/01-original-re.svg').write_text(document(body,(-1,23,84,50),'Original Soft Pause r–e enlarged'))
    parts+=[embed('iterations/01-original-re.svg',40,448,500,298),line('NATIVE COMPACT / 64 · 32 · 16px',40,790,11)]
    for size,x in [(64,50),(32,160),(16,230)]:
        parts+=[embed(f'originals/02-icon{"-16" if size==16 else ""}-mono.svg',x,820, size,size),line(f'{size}px',x,910,11)]
    # Credible 390px mobile header with a 200px saved logo.
    parts += [rect(722,445,390,526,'#FFFFFF',stroke=LINE),line('390px MOBILE / ORIGINAL AT 200px',722,417,11),
              line('9:41',742,470,11,weight=650)]
    for y in (505,510,515):parts.append(rect(742,y,17,1.5,INK))
    parts += [embed('originals/02-light.svg',817,481,200,45),line('Search',1050,510,10),rect(738,542,358,1,LINE),
              line('India     World     Business     Culture',742,573,11),line('THE DAILY EDITION',742,623,10,CRIMSON,650),
              label('A city changes.',741,666,30,family='Newsreader',weight=500),
              label('So does daily life.',741,702,30,family='Newsreader',weight=500),
              line('Coverage and context, gathered together.',742,738,12),line('Illustrative article · 4 min read',742,770,10,GRAY),
              rect(742,805,342,1,LINE),line('MORE FROM THE EDITION',742,840,10),
              label('The stories to follow',741,880,25,family='Newsreader',weight=500),
              line('Preview uses the supplied Newsreader and Manrope.',40,987,12,GRAY),
              line('Observed: straight cropped faces; 2.7-unit slot; small round detached tip.',40,1021,13),
              line('Hypothesis to test: a shoulder-shaped tip may be read more readily as part of r.',40,1046,13)]
    (ROOT/'iterations/01-diagnosis.svg').write_text(svg(''.join(parts),w,h))


def pass2():
    versions=[BASE]+CUTS;w,h=1360,1290
    parts=title('02 / interruption','A pause drawn into the shoulder.',w,h)
    parts.append(line('ONE COLOR FIRST / identical font and spacing in all four constructions',40,135,13,GRAY))
    for i,cfg in enumerate(versions):
        key=f'iterations/02-{i}';save_word(cfg,Path(key))
        body,tip=paused_r(**{k:cfg[k] for k in ('weight','opsz','top','bottom','gap','handle')})
        (ROOT/f'{key}-initial.svg').write_text(document(f'<path fill="{INK}" d="{body}{tip}"/>',(0,-46,44,48),cfg['name']))
        y=177+i*260
        parts += [line(cfg['name'],40,y,15,CRIMSON,650),line(f"top {cfg['top']:g} / bottom {cfg['bottom']:g} / nominal gap {cfg['gap']:g} / curve handle {cfg['handle']:g}",40,y+26,11,GRAY),
                  embed(f'{key}-initial.svg',44,y+50,134,147),embed(f'{key}-mono.svg',260,y+36,1010,185),rect(40,y+238,1278,1,LINE)]
    parts += [line('The original exterior curves and stem remain native. Only the two separation faces change.',40,1250,12,GRAY)]
    (ROOT/'iterations/02-interruption.svg').write_text(svg(''.join(parts),w,h))


FONT_STUDY=[dict(CUTS[1],name='580 / 20 — quieter',weight=580),
            dict(CUTS[1],name='610 / 20 — carried master'),
            dict(CUTS[1],name='620 / 14 — open text construction',weight=620,opsz=14),
            dict(CUTS[1],name='620 / 28 — more contrast',weight=620,opsz=28),
            dict(CUTS[1],name='640 / 20 — stronger mass',weight=640)]
FONT_PICK=dict(CUTS[1],name='600 / 18 — balanced',weight=600,opsz=18)


def pass3():
    w,h=1440,1580;parts=title('03 / typographic color','How much ink does the name need?',w,h)
    parts += [line('MATCHED r X-HEIGHT / actual supplied variable-font instances',40,134,13,GRAY)]
    for i,cfg in enumerate(FONT_STUDY):
        name=Path(f'iterations/03-{i}');save_word(cfg,name)
        y=180+i*266
        xheight=-min(p[1] for s in contours('r',cfg['weight'],cfg['opsz']) for seg in s for p in seg)
        l,t,r,b=bounds(cfg);scale=80/xheight
        parts += [line(cfg['name'],40,y,15,CRIMSON,650),
                  embed(f'{name}-mono.svg',40,y+36,(r-l+2)*scale,(b-t+2)*scale),
                  line('160px / native',1090,y+31,11,GRAY),embed(f'{name}-mono.svg',1090,y+49,160),
                  line('200px / native',1090,y+122,11,GRAY),embed(f'{name}-mono.svg',1090,y+140,200),
                  rect(40,y+232,1355,1,LINE)]
    parts += [line('Large specimens share an 80-unit rendered x-height; native header specimens share the stated width.',40,1540,12,GRAY)]
    (ROOT/'iterations/03-font-color.svg').write_text(svg(''.join(parts),w,h))

    parts=title('03b / font decision','A modest adjustment to the starting weight.',1280,770)
    for i,cfg in enumerate([CUTS[1],FONT_PICK]):
        key=Path(f'iterations/03b-{i}');save_word(cfg,key);y=160+i*276
        l,t,r,b=bounds(cfg);xh=-min(p[1] for s in contours('r',cfg['weight'],cfg['opsz']) for seg in s for p in seg);scale=85/xh
        parts += [line(cfg['name']+' / '+str(cfg['weight'])+' / '+str(cfg['opsz']),40,y,14,CRIMSON,650),
                  embed(f'{key}-mono.svg',40,y+35,(r-l+2)*scale,(b-t+2)*scale),
                  line('200px / mono',970,y+35,11,GRAY),embed(f'{key}-mono.svg',970,y+52,200),
                  line('200px / light',970,y+122,11,GRAY),embed(f'{key}-light.svg',970,y+138,200)]
    parts += [line('600 / 18 retains the lively round counters, with a little less mass in the stems and paired t letters.',40,732,12,GRAY)]
    (ROOT/'iterations/03b-font-decision.svg').write_text(svg(''.join(parts),1280,770))


SPACING_STUDY=[dict(FONT_PICK,name='Font choice / inherited spacing'),
               dict(FONT_PICK,name='Tighter throughout',spacing={**BASE['spacing'],'re':-.8,'ed':-.65,'d ':-2.5,' l':-1.,'le':-.3,'et':-.5,'tt':-.6,'te':-.4,'er':-.5}),
               dict(FONT_PICK,name='Optical rhythm',spacing={'re':-.35,'ed':-.3,'d ':-1.8,' l':-.6,'le':.15,'et':.15,'tt':.3,'te':-.1,'er':-.2})]
POLISH=[dict(SPACING_STUDY[-1],name='Carried master / 0.60 handles'),
        dict(SPACING_STUDY[-1],name='Rounder faces / 0.95 handles',handle=.95),
        dict(SPACING_STUDY[-1],name='Balanced shoulder / 0.75 handles',top=28.6,bottom=27.5,gap=2.6,handle=.75)]
MASTER=dict(POLISH[-1],name='Soft Pause / recommended')
MICRO_STUDY=[dict(MASTER,name='Standard / unadjusted 16px',scale=2.04),
             dict(MASTER,name='650 / 14 / gap 3.2',weight=650,opsz=14,gap=3.2,scale=2.16),
             dict(MASTER,name='660 / 12 / gap 3.4',weight=660,opsz=12,gap=3.4,scale=2.16),
             dict(MASTER,name='600 / 18 / gap 3.0 / larger',gap=3.,scale=2.2)]
MICRO_PICK=dict(MASTER,name='Soft Pause / 16px optical',weight=650,opsz=14,gap=2.9,scale=2.16)
MICRO_REVIEW=[MICRO_PICK,
              dict(MICRO_PICK,name='650 / 14 / proportionate cut',top=32.1,bottom=30.9,gap=3.1,handle=.85),
              dict(MASTER,name='640 / 18 / proportionate cut',weight=640,top=29.6,bottom=28.4,gap=3.,scale=2.2,handle=.75)]
SMALL=dict(MICRO_REVIEW[-1],name='Soft Pause / 16px optical')
ALTERNATIVE=dict(MASTER,name='Upright Pause / close alternative',top=28.7,bottom=28.4,gap=2.55)


def pass4():
    w,h=1360,1310;parts=title('04 / spacing','Read the spaces all the way across.',w,h)
    parts += [line('Same font and custom r / three complete spacing sequences',40,134,13,GRAY)]
    for i,cfg in enumerate(SPACING_STUDY):
        key=Path(f'iterations/04-{i}');save_word(cfg,key);y=180+i*300
        parts += [line(cfg['name'],40,y,15,CRIMSON,650),embed(f'{key}-mono.svg',55,y+40,1230,224),rect(40,y+270,1278,1,LINE)]
    selected=SPACING_STUDY[-1];xs,_=positions(selected['weight'],selected['opsz'],selected['spacing'])
    parts += [line('Optical deltas, added to the font kerning / 100-unit em',40,1130,12,CRIMSON,650)]
    pairs=['re','ed','d ',' l','le','et','tt','te','er']
    for i,p in enumerate(pairs):
        parts += [line(p.replace(' ','space'),40+i*142,1165,13,INK,650),line(f"{selected['spacing'][p]:+.2f}",40+i*142,1194,13,GRAY)]
    parts += [line('The tighter sequence compresses tt and the word interval. Optical rhythm gives the paired t letters more air.',40,1254,12,GRAY),
              line('r–e closes only 0.35 units; the terminal keeps a clear buffer before the e outline.',40,1280,12,GRAY)]
    (ROOT/'iterations/04-spacing.svg').write_text(svg(''.join(parts),w,h))
    rows=[]
    for i,ch in enumerate('red letter'):
        rows.append(dict(index=i,letter=ch,x=round(xs[i],5)))
    (ROOT/'sources/spacing-study.json').write_text(json.dumps({'inherited':SPACING_STUDY[0]['spacing'],'selected_deltas':selected['spacing'],'positions':rows},indent=2)+'\n')


def pass5():
    w,h=1440,1080;parts=title('05 / drawing','Two new faces. Native curves everywhere else.',w,h)
    parts += [line('Same weight, optical size and spacing / outline faces inspected at high magnification',40,134,13,GRAY)]
    for i,cfg in enumerate(POLISH):
        key=Path(f'iterations/05-{i}');save_word(cfg,key)
        body,tip=paused_r(**{k:cfg[k] for k in ('weight','opsz','top','bottom','gap','handle')})
        r=f'<path fill="{INK}" d="{body}"/><path fill="{INK}" d="{tip}"/>'
        (ROOT/f'{key}-initial.svg').write_text(document(r,(0,-46,44,48),cfg['name']))
        (ROOT/f'{key}-face.svg').write_text(document(r,(23,-46,20,17),cfg['name']+' facing edges'))
        x=40+i*465
        parts += [line(cfg['name'],x,183,13,CRIMSON,650),embed(f'{key}-initial.svg',x+25,216,290,317),
                  line('FACING EDGES / enlarged native outline',x,586,10,GRAY),embed(f'{key}-face.svg',x,610,395,336),
                  embed(f'{key}-mono.svg',x,966,400)]
    (ROOT/'iterations/05-drawing.svg').write_text(svg(''.join(parts),w,h))


def compact(cfg,theme='mono',scale=2.04,dx=0,dy=0):
    fg=BLUSH if theme=='dark' else INK;accent=fg if theme=='mono' else CORAL
    body,tip=paused_r(**{k:cfg[k] for k in ('weight','opsz','top','bottom','gap','handle')})
    f=font('Newsreader',cfg['weight'],cfg['opsz']);gs=f.getGlyphSet();p=BoundsPen(gs);gs['r'].draw(p)
    l,b,r,t=p.bounds;l,b,r,t=l/20,-t/20,r/20,-b/20
    tx=64-(l+r)/2*scale+dx;ty=64-(b+t)/2*scale+dy
    return f'<g id="initial" transform="translate({tx:.8f} {ty:.8f}) scale({scale})"><path id="r-body" fill="{fg}" d="{body}"/><path id="r-terminal" fill="{accent}" d="{tip}"/></g>'


def save_compact(cfg,stem,scale=2.04,dx=0,dy=0):
    for theme in ('mono','light','dark'):
        (ROOT/f'{stem}-{theme}.svg').write_text(document(compact(cfg,theme,scale,dx,dy),(0,0,128,128),cfg['name']+' / compact '+theme))


def pass6():
    save_word(MASTER,Path('wordmark'))
    save_compact(MASTER,'compact')
    for i,cfg in enumerate(MICRO_STUDY):
        save_compact(cfg,f'iterations/06-compact-{i}',cfg['scale'])
    # Label plate is composed with actual PNGs by pixels.mjs; never vector enlargement.
    w,h=1200,940;parts=title('06 / reduction','Judge the pixels that will actually be seen.',w,h)
    parts += [line('Native 64px / 32px / 16px',40,145,12,GRAY),line('The same 16px PNG, enlarged 8× with nearest-neighbor sampling',445,145,12,GRAY)]
    for i,cfg in enumerate(MICRO_STUDY):
        y=176+i*176
        parts += [line(cfg['name'],40,y+20,13,CRIMSON,650),line('mono',452,y+20,11,GRAY),line('light',628,y+20,11,GRAY),line('dark',804,y+20,11,GRAY),
                  rect(40,y+145,1115,1,LINE)]
    parts += [line('The standard mark comes directly from the wordmark. The small candidates keep the same shoulder interruption.',40,922,12,GRAY)]
    (ROOT/'iterations/06-reduction-labels.svg').write_text(svg(''.join(parts),w,h))
    save_compact(MICRO_PICK,'compact-16',MICRO_PICK['scale'])
    save_compact(MICRO_PICK,'iterations/06b-compact',MICRO_PICK['scale'])
    for i,cfg in enumerate(MICRO_REVIEW):
        save_compact(cfg,f'iterations/06c-compact-{i}',cfg['scale'])
    save_compact(SMALL,'compact-16',SMALL['scale'])
    for theme in ('mono','light','dark'):
        for suffix,cfg,scale in [('',MASTER,2.04),('-16',SMALL,SMALL['scale'])]:
            mark=compact(cfg,theme,scale);background=INK if theme=='dark' else PAPER if theme=='light' else '#FFFFFF'
            for shape in ('square','circle'):
                base=rect(0,0,128,128,background) if shape=='square' else f'<circle cx="64" cy="64" r="64" fill="{background}"/>'
                placed=mark if shape=='square' else '<g transform="translate(7.68 7.68) scale(.88)">'+mark+'</g>'
                (ROOT/f'contexts/avatar-{shape}{suffix}-{theme}.svg').write_text(svg(base+placed,128,128,'Soft Pause / '+shape+' avatar '+theme))


def mobile(theme):
    dark=theme=='dark';fg=BLUSH if dark else INK;bg=INK if dark else PAPER;rule='#5A4C52' if dark else LINE;muted='#CAB9BE' if dark else GRAY
    p=[rect(0,0,390,640,bg),line('9:41',24,24,12,fg,650)]
    for y in (66,71,76):p.append(rect(24,y,18,1.5,fg))
    p += [embed(f'wordmark-{theme}.svg',95,48,200),
          '<circle cx="344" cy="68" r="6" fill="none" stroke="'+fg+'" stroke-width="1.6"/><path d="M348.5 72.5L353 77" fill="none" stroke="'+fg+'" stroke-width="1.6"/>',
          rect(20,101,350,1,rule),line('India',24,131,11,fg,550),line('World',96,131,11,fg,550),line('Business',173,131,11,fg,550),line('Culture',286,131,11,fg,550),
          rect(20,151,350,1,rule),line('THE DAILY EDITION',24,188,10,CORAL if dark else CRIMSON,650),
          label('A city changes.',23,239,36,fg,'Newsreader',500),label('So does daily life.',23,282,36,fg,'Newsreader',500),
          line('Coverage and context, gathered together.',24,322,12,fg),line('Illustrative article · 4 min read',24,351,10,muted),
          rect(24,389,342,1,rule),line('MORE FROM THE EDITION',24,420,10,fg,600),
          label('The stories to follow',23,460,27,fg,'Newsreader',500),line('Connections across today’s coverage.',24,491,12,fg),
          rect(24,524,342,1,rule),label('What changes next?',23,565,27,fg,'Newsreader',500),line('Illustrative edition preview',24,594,11,muted)]
    return svg(''.join(p),390,640,'390px mobile viewport / 200px Soft Pause wordmark / '+theme)


def pass7():
    save_word(ALTERNATIVE,Path('alternatives/upright-wordmark'))
    save_compact(ALTERNATIVE,'alternatives/upright-compact')
    for theme in ('light','dark'):(ROOT/f'contexts/mobile-{theme}.svg').write_text(mobile(theme))
    p=[rect(0,0,1440,650,PAPER),line('FRIDAY EDITION',64,105,11,CRIMSON,650),line('India & the world',64,128,12,GRAY),
       embed('wordmark-light.svg',560,55,320),line('Read the edition',1241,109,12,INK,600),rect(64,156,1312,1,INK)]
    for x,txt in [(419,'India'),(528,'World'),(638,'Business'),(783,'Technology'),(944,'Culture')]:p.append(line(txt,x,186,12,INK,600))
    p += [rect(64,210,1312,1,LINE),line('THE DAILY EDITION',64,253,11,CRIMSON,650),
          label('A city changes.',62,325,60,family='Newsreader',weight=500),label('So does daily life.',62,391,60,family='Newsreader',weight=500),
          line('Coverage and context, gathered together.',64,440,16),line('Illustrative headline · 4 min read',64,476,12,GRAY),
          rect(955,255,1,329,LINE),line('IN THIS EDITION',991,275,11,INK,650),label('The stories to follow',990,322,30,family='Newsreader',weight=500),
          line('Connections across today’s coverage.',991,351,13),rect(991,384,385,1,LINE),label('What changes next?',990,428,30,family='Newsreader',weight=500),
          line('Illustrative edition preview',991,457,12,GRAY),rect(64,589,1312,1,INK),line('NEWSREADER HEADLINES / MANROPE INTERFACE / 320px WORDMARK',64,620,10,GRAY)]
    (ROOT/'contexts/desktop-masthead.svg').write_text(svg(''.join(p),1440,650,'Desktop masthead / Soft Pause at 320px'))
    p=[rect(0,0,760,420,INK),embed('wordmark-dark.svg',36,32,240),embed('compact-dark.svg',652,26,64,64),
       line('THE BIG PICTURE',36,133,11,CORAL,650),label('A city changes.',34,208,52,BLUSH,'Newsreader',500),
       label('So does daily life.',34,270,52,BLUSH,'Newsreader',500),rect(36,323,688,1,'#615158'),line('Illustrative shared article',36,366,12,BLUSH),line('4 min read',651,366,11,BLUSH)]
    (ROOT/'contexts/shared-article-dark.svg').write_text(svg(''.join(p),760,420,'Dark shared-article card / Soft Pause'))
    p=[rect(0,0,390,106,'#EEECE8'),rect(10,10,254,41,'#FFFFFF',8),embed('compact-16-mono.svg',22,23,16,16),
       line('Red Letter — The Daily Edition',48,35,11),line('×',238,34,13,GRAY),rect(0,52,390,54,'#FFFFFF'),rect(18,64,354,29,PAPER,14),line('redletter.example',38,83,11,GRAY)]
    (ROOT/'contexts/favicon-placement.svg').write_text(svg(''.join(p),390,106,'Illustrative browser tab / actual 16px Soft Pause mark'))
    # All five header widths are native, with no smooth enlargement substituted.
    w,h=1320,620;p=title('07 / application widths','The name first. The detail follows.',w,h)
    p += [line('Native wordmark widths / identical geometry across light, dark and mono',40,135,13,GRAY)]
    for i,theme in enumerate(('mono','light','dark')):
        x=40+i*426;bg=INK if theme=='dark' else PAPER if theme=='light' else '#FFFFFF';fg=BLUSH if theme=='dark' else INK
        p += [rect(x,166,400,389,bg),line(theme.upper(),x+20,193,11,fg,650)]
        for j,size in enumerate((120,160,200,240,320)):
            y=214+j*62
            p += [line(f'{size}px',x+20,y+25,11,fg),embed(f'wordmark-{theme}.svg',x+75,y,size)]
    p += [line('120px remains legible but the pause becomes a fragile subpixel detail. 160px is the proposed minimum; 200px is preferred on mobile.',40,593,11,GRAY)]
    (ROOT/'iterations/07-widths.svg').write_text(svg(''.join(p),w,h))
    # Whole-application plate, with the 390px views displayed at native width.
    w,h=1440,1550;p=title('07 / context','A publication identity, at its working sizes.',w,h)
    p += [line('390px / LIGHT / 200px WORDMARK',40,148,11),line('390px / DARK / 200px WORDMARK',464,148,11),line('DARK SHARED ARTICLE / 760px ORIGINAL',890,148,10),
          embed('contexts/mobile-light.svg',40,173,390,640),embed('contexts/mobile-dark.svg',464,173,390,640),
          embed('contexts/shared-article-dark.svg',890,173,510,282),line('AVATAR / SQUARE · CIRCULAR / NATIVE 64px',890,500,10)]
    for theme,dy in [('light',0),('dark',116)]:
        p += [rect(890,520+dy,510,96,PAPER if theme=='light' else INK),embed(f'contexts/avatar-square-{theme}.svg',930,536+dy,64,64),embed(f'contexts/avatar-circle-{theme}.svg',1034,536+dy,64,64)]
    p += [embed('contexts/favicon-placement.svg',890,756,390,106),line('DESKTOP MASTHEAD / 1440px ORIGINAL',40,879,11),embed('contexts/desktop-masthead.svg',40,904,1360,614)]
    # Extend the page to accommodate the complete desktop preview without clipping.
    (ROOT/'iterations/07-contexts.svg').write_text(svg(''.join(p),w,1550))


FINAL_REVIEW=[dict(MASTER,name='Narrower pause / 2.35',gap=2.35),
              dict(MASTER,name='Carried master / 2.60'),
              dict(MASTER,name='Wider pause / 2.90',gap=2.9)]


def pass8():
    w,h=1320,1050;p=title('08 / final critique','Keep the opening quiet, and keep the shoulder.',w,h)
    p += [line('Last gap check / native words plus nearest-neighbor enlargements of the same 160px wordmark raster',40,135,12,GRAY)]
    for i,cfg in enumerate(FINAL_REVIEW):
        key=Path(f'iterations/08-{i}');save_word(cfg,key);x=40+i*426
        p += [line(cfg['name'],x,190,14,CRIMSON,650),line('160px / mono',x,228,11,GRAY),embed(f'{key}-mono.svg',x,246,160),
              line('200px / light',x,323,11,GRAY),embed(f'{key}-light.svg',x,341,200),
              line('160px mono initial / identical raster ×10',x,427,10,GRAY),
              line('320px / dark',x,825,11,GRAY),rect(x,844,395,110,INK),embed(f'{key}-dark.svg',x+20,863,320)]
    p += [line('Carry 2.60: 2.35 softens the mono separation too far; 2.90 gives the detached piece more independence. No new letter edit is warranted.',40,1016,11,GRAY)]
    (ROOT/'iterations/08-critique-labels.svg').write_text(svg(''.join(p),w,h))


def pass9():
    w,h=1200,480;p=title('09 / avatar clearance','Give the circular crop its own breathing room.',w,h)
    p += [line('The corner of the larger 16px footprint approaches a circular edge. Uniform 88% placement corrects this.',40,137,12,GRAY),
          line('BEFORE / SAME SQUARE FOOTPRINT',40,186,11,CRIMSON,650),line('AFTER / 88% INSET / SAME DRAWN LETTER',590,186,11,CRIMSON,650),
          line('16px native + exact raster ×10 / mono · light · dark',40,436,11,GRAY)]
    for theme in ('mono','light','dark'):
        bg=INK if theme=='dark' else PAPER if theme=='light' else '#FFFFFF'
        old=f'<circle cx="64" cy="64" r="64" fill="{bg}"/>'+compact(SMALL,theme,SMALL['scale'])
        (ROOT/f'iterations/09-before-circle-{theme}.svg').write_text(svg(old,128,128,'Before / small mark square footprint in circle'))
    (ROOT/'iterations/09-clearance-labels.svg').write_text(svg(''.join(p),w,h))


def editable(cfg,stem,compact_version=False):
    family=f'Newsreader-SP-{cfg["weight"]}-{cfg["opsz"]}'
    stream=io.BytesIO();font('Newsreader',cfg['weight'],cfg['opsz']).save(stream)
    (ROOT/f'fonts/Newsreader-wght{cfg["weight"]}-opsz{cfg["opsz"]}.ttf').write_bytes(stream.getvalue())
    data=base64.b64encode(stream.getvalue()).decode()
    style=f'<style>@font-face{{font-family:{family};src:url(data:font/ttf;base64,{data}) format("truetype");font-weight:{cfg["weight"]}}}text{{font-synthesis:none;font-kerning:none}}</style>'
    if compact_version:
        art=compact(cfg,'light',cfg.get('scale',2.04));box=(0,0,128,128)
        # The initial itself is node-editable; its actual font reference is a hidden guide.
        art+=f'<g id="native-font-guide" display="none"><text x="0" y="0" font-family="{family}" font-weight="{cfg["weight"]}" font-size="100">r</text></g>'
    else:
        body,tip=paused_r(**{k:cfg[k] for k in ('weight','opsz','top','bottom','gap','handle')})
        art=f'<g id="custom-initial"><path id="r-body" fill="{INK}" d="{body}"/><path id="r-terminal" fill="{CORAL}" d="{tip}"/></g>'
        xs,_=positions(cfg['weight'],cfg['opsz'],cfg['spacing'])
        for i,ch in enumerate('red letter'):
            if i and ch!=' ':art+=f'<text id="editable-{i}-{ch}" x="{xs[i]:.5f}" y="0" font-size="100" font-family="{family}" font-weight="{cfg["weight"]}" fill="{INK}">{ch}</text>'
        l,t,r,b=bounds(cfg);box=(l-1,t-1,r-l+2,b-t+2)
    meta='<metadata>'+escape(json.dumps({'font_instance':{'wght':cfg['weight'],'opsz':cfg['opsz']},'custom_initial':'Editable vector nodes; ordinary letters are live font glyphs.','construction':{k:cfg[k] for k in ('top','bottom','gap','handle')},'spacing':cfg.get('spacing')}))+'</metadata>'
    (ROOT/f'{stem}-editable.svg').write_text(document(style+meta+art,box,cfg['name']+' / editable source'))


def final_assets():
    editable(MASTER,'wordmark')
    editable(MASTER,'compact',True)
    editable(SMALL,'compact-16',True)
    # Crop only the copied canvas for a fair comparison; saved original paths stay intact.
    l,t,r,b=bounds(BASE)
    for theme in ('mono','light','dark'):
        tree=ET.parse(ROOT/f'originals/02-{theme}.svg').getroot()
        tree.set('viewBox',f'{l-1} {t+70-1} {r-l+2} {b-t+2}')
        (ROOT/f'originals/02-comparison-{theme}.svg').write_text(ET.tostring(tree,encoding='unicode'))
    letter_x,_=positions(MASTER['weight'],MASTER['opsz'],MASTER['spacing'])
    body,tip=paused_r(**{k:MASTER[k] for k in ('weight','opsz','top','bottom','gap','handle')})
    xh=-min(p[1] for c in contours('r',MASTER['weight'],MASTER['opsz']) for s in c for p in s)
    metadata={'status':'Approved by user on 2026-10-02; reader feedback and production integration deferred',
              'recommended':MASTER,'small_size':SMALL,'close_alternative':ALTERNATIVE,
              'palette':{'Letter Coral':CORAL,'Printing Ink':INK,'Soft Blush':BLUSH,'Editorial Crimson':CRIMSON,'Warm Paper':PAPER},
              'geometry':{'units_per_em':100,'wordmark_bounds':bounds(MASTER),'compact_frame':128,'standard_scale':2.04,'small_scale':2.2,'circular_placement_scale':.88,'r_body':body,'r_terminal':tip},
              'letter_positions':[{'letter':ch,'x':round(x,5)} for ch,x in zip('red letter',letter_x)],
              'usage':{'minimum_wordmark_px':160,'preferred_mobile_wordmark_px':200,'minimum_compact_px':16,'small_version_below_px':32,'clear_space_em_units':xh/2},
              'fonts':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in [ROOT/'fonts/Newsreader.ttf',ROOT/'fonts/Manrope.ttf']},
              'recognition_question':'Do readers perceive the detached piece as the end of r, and does the lowercase masthead feel assured to the intended audience?'}
    (ROOT/'sources/master.json').write_text(json.dumps(metadata,indent=2)+'\n')
    # A study crop of the actual final r–e; full name remains the primary asset.
    art,_=word(MASTER,'light')
    (ROOT/'previews/initial-re.svg').write_text(document(art,(0,-47,85,49),'Refined r and e / actual master crop'))


def final_boards():
    w,h=1440,1570;p=[rect(0,0,w,h,PAPER),line('RED LETTER / SOFT PAUSE / REFINED PROPOSAL',48,47,12,CRIMSON,650),
          embed('wordmark-light.svg',140,112,1160),line('Newsreader 600 / optical size 18. One drawn interruption in the first r.',48,359,15),
          line('Proposal for discussion · Nine refinement passes · Existing production branding preserved',48,389,12,GRAY),
          rect(48,424,1344,1,LINE),line('ORIGINAL SOFT PAUSE',48,464,11,GRAY,650),line('RECOMMENDED REFINEMENT',760,464,11,CRIMSON,650),
          embed('originals/02-comparison-light.svg',48,498,620),embed('wordmark-light.svg',760,498,620),
          line('Cropped vertical faces; a short rounded tip.',48,648,12,GRAY),line('Curved oblique faces; more shoulder in the terminal.',760,648,12,GRAY),
          rect(48,685,1344,1,LINE),line('ONE COLOR / CONSTRUCTION BEFORE ACCENT',48,725,11,GRAY,650),embed('wordmark-mono.svg',48,767,650),
          line('DARK / SAME GEOMETRY',760,725,11,GRAY,650),rect(736,746,656,171,INK),embed('wordmark-dark.svg',760,767,620),
          line('THE r–e RELATIONSHIP / ACTUAL MASTER',48,968,11,GRAY,650),embed('previews/initial-re.svg',48,1004,510,294),
          line('COMPACT / SAME INITIAL',760,968,11,GRAY,650)]
    for size,x in [(64,760),(32,882),(16,976)]:
        p += [embed(f'compact{"-16" if size==16 else ""}-light.svg',x,1010+64-size,size,size),line(f'{size}px',x,1102,11,GRAY)]
    p += [line('Standard r at 64/32px. Explicit 640/18 version below 32px.',760,1146,12),
          line('At 16px the opening becomes a subtle pixel seam.',760,1170,12),
          line('Minimum name width: 160px. Preferred mobile width: 200px.',760,1218,12),
          line('Circular avatars use a centered 88% inset.',760,1242,12),
          rect(48,1342,1344,1,LINE),line('CLOSE ALTERNATIVE / UPRIGHT PAUSE',48,1381,11,GRAY,650),embed('alternatives/upright-wordmark-light.svg',48,1411,500),
          line('The more upright opening is calmer, but follows the rising shoulder less closely.',646,1450,12),
          line('Reader feedback remains necessary: does the terminal belong to r at first glance?',646,1476,12)]
    (ROOT/'proposal.svg').write_text(svg(''.join(p),w,h,'Red Letter / refined Soft Pause proposal'))
    # Major decisions at a common apparent type size.
    w,h=1800,1360;p=title('iteration contact sheet','The decisions that changed the drawing.',w,h)
    p += [line('Wordmark studies share a 50px r x-height. Compact examples are native 64/32/16px; mobile crop is 390px wide.',40,134,12,GRAY)]
    studies=[('01 / Original','originals/02-comparison-mono.svg',BASE,'Vertical clip, 610/20; starting benchmark.'),
             ('02 / Curved opening','iterations/02-2-mono.svg',CUTS[1],'Native outer curves; two drawn oblique faces.'),
             ('03 / Typographic color','iterations/03b-1-mono.svg',FONT_PICK,'600/18; a little less dense, still assured.'),
             ('04 / Optical spacing','iterations/04-2-mono.svg',SPACING_STUDY[-1],'More air through tt; a shorter word interval.'),
             ('05 / Drawing polish','iterations/05-2-mono.svg',MASTER,'Slightly earlier cut; 0.75-unit smooth handles.'),
             ('06 / Optical small r',None,None,'640/18; proportionate cut and larger footprint.'),
             ('07 / Mobile presence',None,None,'200px wordmark; 160px proposed minimum.'),
             ('08 / Stable master','wordmark-mono.svg',MASTER,'Retain 2.60 gap; further movement weakens balance.'),
             ('09 / Circular clearance',None,None,'Same letter, centered at 88% inside the circle.')]
    for i,(name,file,cfg,note) in enumerate(studies):
        x=40+(i%3)*587;y=168+(i//3)*388
        p += [rect(x,y,547,360,'#FFFFFF'),line(name,x+20,y+33,14,CRIMSON,650),line(note,x+20,y+64,11,GRAY)]
        if file:
            xh=-min(q[1] for c in contours('r',cfg['weight'],cfg['opsz']) for s in c for q in s);l,t,r,b=bounds(cfg);scale=50/xh
            p += [embed(file,x+25,y+116,(r-l+2)*scale,(b-t+2)*scale)]
            body,tip=paused_r(**{k:cfg[k] for k in ('weight','opsz','top','bottom','gap','handle')})
            p += [f'<svg x="{x+25}" y="{y+234}" width="91" height="100" viewBox="0 -46 44 48"><path fill="{INK}" d="{body}{tip}"/></svg>',line('Initial / same contour construction',x+143,y+287,11,GRAY)]
        elif i==6:
            tree=ET.parse(ROOT/'contexts/mobile-light.svg').getroot();tree.set('viewBox','0 0 390 153')
            (ROOT/'previews/mobile-header-crop.svg').write_text(ET.tostring(tree,encoding='unicode'))
            p += [embed('previews/mobile-header-crop.svg',x+25,y+107,390,153)]
        else:
            for size,offset in [(64,25),(32,139),(16,223)]:
                file=f'compact{"-16" if size==16 else ""}-mono.svg' if i==5 else f'contexts/avatar-circle{"-16" if size==16 else ""}-mono.svg'
                p += [embed(file,x+offset,y+139+64-size,size,size),line(f'{size}px',x+offset,y+235,11,GRAY)]
            p += [line('Open the pixel proof for the exact nearest-neighbor rasters.',x+25,y+309,11,GRAY)]
    (ROOT/'iteration-contact-sheet.svg').write_text(svg(''.join(p),w,h,'Soft Pause / nine deliberate refinement passes'))
    # Usage sheet: clear space is half the actual r x-height.
    w,h=1280,860;p=title('usage sheet / proposal','A small set of rules, tied to the artwork.',w,h)
    l,t,r,b=bounds(MASTER);scale=650/(r-l+2);q=22.118*scale;x,y=80,177
    p += [f'<rect x="{x+scale-q}" y="{y+scale-q}" width="{(r-l)*scale+2*q}" height="{(b-t)*scale+2*q}" fill="none" stroke="{LINE}" stroke-dasharray="5 5"/>',
          embed('wordmark-light.svg',x,y,650),line('Q = half the lowercase r x-height',80,362,12,GRAY),line('Keep at least Q clear on all sides of the drawn wordmark.',80,388,12),
          line('WORDMARK',866,180,11,CRIMSON,650),line('160px minimum width',866,214,16,weight=650),line('200px preferred in a 390px mobile header',866,244,12),
          line('COMPACT',866,296,11,CRIMSON,650),line('16px minimum',866,330,16,weight=650),line('Small optical version below 32px.',866,360,12),line('Standard version at 32px and above.',866,386,12),
          line('AVATAR',80,452,11,CRIMSON,650),line('Use supplied square or circular placements.',80,480,12),line('Circular crop: centered 88% inset of the compact frame.',80,506,12),
          line('THEMES',650,452,11,CRIMSON,650),line('Light: Printing Ink + Letter Coral on Warm Paper.',650,480,12),line('Dark: Soft Blush + Letter Coral on Printing Ink.',650,506,12),line('One color: both contours use the same solid fill.',650,532,12)]
    colors=[('Letter Coral',CORAL),('Printing Ink',INK),('Soft Blush',BLUSH),('Editorial Crimson',CRIMSON),('Warm Paper',PAPER)]
    for i,(name,color) in enumerate(colors):
        xx=40+i*244;p += [rect(xx,596,222,95,color,stroke=LINE if color==PAPER else None),line(name,xx,720,13,weight=650),line(color,xx,746,12,GRAY)]
    p += [line('Uniform scaling; retain the two-piece r. Do not re-space, stretch, redraw a dot or mix theme geometries.',40,800,12),line('Proposal only. Logo approval and production integration are separate decisions.',40,826,11,CRIMSON)]
    (ROOT/'usage-sheet.svg').write_text(svg(''.join(p),w,h,'Soft Pause / proposed usage sheet'))


def presentation():
    # Static local page: actual-size images have fixed pixel dimensions.
    themes=''.join(f'<figure class="theme-stage {theme}"><img src="wordmark-{theme}.svg" alt="Red Letter in {theme}"><figcaption>{title}</figcaption></figure>' for theme,title in [('mono','One color'),('light','Printing Ink + Letter Coral'),('dark','Soft Blush + Letter Coral')])
    native=''
    for theme in ('mono','light','dark'):
        figures=''.join(f'<figure><img src="previews/compact-{theme}-{size}.png" width="{size}" height="{size}" alt="{theme} compact at {size} pixels"><figcaption>{size}px'+(' · optical' if size==16 else ' · standard')+'</figcaption></figure>' for size in (64,32,16))
        native+=f'<div class="native-strip {theme}"><span>{theme}</span>{figures}<figure><img src="previews/compact-{theme}-16-nearest.png" width="128" height="128" alt="The same 16px raster enlarged eight times"><figcaption>same 16px PNG ×8</figcaption></figure></div>'
    avatars=''
    for theme in ('mono','light','dark'):
        avatars+=f'<div class="avatar-row"><span>{theme}</span>'
        for shape in ('square','circle'):
            avatars+=f'<div class="avatar-set {theme}"><span>{shape}</span>'
            for size in (64,32,16):avatars+=f'<img src="previews/avatar-{shape}-{theme}-{size}.png" width="{size}" height="{size}" alt="{theme} {shape} avatar at {size}px">'
            avatars+='</div>'
        avatars+='</div>'
    width_rows=''
    for width in (120,160,200,240,320):
        width_rows+=f'<div class="width-row"><span>{width}px'+(' · proposed minimum' if width==160 else ' · preferred mobile' if width==200 else '')+f'</span><img src="previews/wordmark-light-{width}.png" width="{width}" alt="Wordmark at {width} pixels"></div>'
    steps=[('01','Diagnosis','Straight saved clips; dot-like detached tip.','01-diagnosis'),('02','Interruption','Curved oblique faces carry more shoulder.','02-interruption'),('03','Font color','600/18 gives a slightly lighter, round reading.','03-font-color'),('03b','Font decision','Matched-scale comparison with 610/20.','03b-font-decision'),('04','Whole-name spacing','Loosen tt; tighten the word interval modestly.','04-spacing'),('05','Drawing polish','Tangent-following faces; native outer curves.','05-drawing'),('06','Native reduction','Actual pixels expose the too-large terminal.','06-reduction'),('06b','Small opening','Test a narrower opening.','06b-small-decision'),('06c','Small proportions','640/18 retains the closer shoulder relationship.','06c-proportions'),('07','Header widths','160px minimum, 200px preferred on mobile.','07-widths'),('08','Final critique','Retain the carried gap after a last comparison.','08-final-critique'),('09','Circular clearance','An 88% centered inset clears the crop.','09-avatar-clearance')]
    process=''.join(f'<details><summary><span>{n} / {name}</span><span>{text}</span></summary><a href="iterations/{file}.png" target="_blank"><img class="full" loading="lazy" src="iterations/{file}.png" alt="{name} comparison plate"></a></details>' for n,name,text,file in steps)
    downloads=''.join(f'<li><a href="{stem}-{theme}.svg" download>{label} · {theme} SVG</a></li>' for label,stem in [('Wordmark','wordmark'),('Compact','compact'),('16px optical compact','compact-16')] for theme in ('mono','light','dark'))
    page='''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><link rel="icon" type="image/svg+xml" href="compact-16-mono.svg"><title>Red Letter — Soft Pause refinement</title><style>
@font-face{font-family:Newsreader;src:url(fonts/Newsreader.ttf);font-weight:200 800;font-display:swap}@font-face{font-family:Manrope;src:url(fonts/Manrope.ttf);font-weight:200 800;font-display:swap}
*{box-sizing:border-box}body{margin:0;background:#FAF9F6;color:#242325;font:14px/1.65 Manrope,Arial,sans-serif}main{max-width:1420px;margin:auto;padding:38px 40px 70px}a{color:inherit;text-underline-offset:4px}a:hover{color:#A32846}a:focus-visible,summary:focus-visible{outline:3px solid #A32846;outline-offset:5px}.eyebrow{font-size:11px;letter-spacing:.12em;text-transform:uppercase;font-weight:650;color:#A32846}.hero{padding:64px 34px 40px}.hero img{width:100%;height:auto;display:block}.hero-note{display:grid;grid-template-columns:1fr 1fr;gap:50px;padding:12px 0 28px}.hero-note p{max-width:62ch}h1,h2,h3{font-family:Newsreader,Georgia,serif;font-weight:550;line-height:1.1}h1{font-size:36px;margin:0 0 15px}h2{font-size:39px;margin:10px 0 22px}h3{font-size:26px;margin:0 0 16px}nav{display:flex;gap:26px;flex-wrap:wrap;border-top:1px solid #D8D4CE;border-bottom:1px solid #D8D4CE;padding:17px 0;font-size:12px}section{padding:42px 0;border-bottom:1px solid #D8D4CE;scroll-margin-top:10px}.intro{max-width:78ch}.pair{display:grid;grid-template-columns:1fr 1fr;gap:28px}.tile{background:white;padding:24px}.tile img{width:100%;height:auto;display:block}.tile p{font-size:12px;max-width:65ch}.label{font-size:11px;font-weight:650;color:#716C70;margin-bottom:25px}.theme-grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:18px}.theme-stage{margin:0;padding:32px 22px 20px}.theme-stage img{width:100%;height:auto;display:block;margin:20px 0 32px}.theme-stage figcaption{font-size:11px}.mono{background:#FFFFFF;color:#242325}.light{background:#FAF9F6;color:#242325}.dark{background:#242325;color:#FFDDDD}.full{width:100%;height:auto;display:block}.context-pair{display:grid;grid-template-columns:390px 390px;gap:36px;overflow-x:auto}.context-pair figure{margin:0}.context-pair img{width:390px;height:640px;display:block}.caption{font-size:11px;color:#716C70;margin:12px 0 22px}.width-proof{padding:28px;background:white;overflow:auto}.width-row{display:flex;align-items:center;gap:35px;margin:24px 0}.width-row>span{width:205px;flex-shrink:0;font-size:11px}.width-row img{max-width:none;flex-shrink:0}.native-strip{display:flex;align-items:end;gap:48px;padding:24px 28px;margin:18px 0;overflow:auto}.native-strip>span{width:75px;align-self:center;font-size:12px}.native-strip figure{margin:0;flex-shrink:0}.native-strip img{display:block;max-width:none}.native-strip figcaption{font-size:10px;margin-top:15px}.avatar-row{display:flex;align-items:center;gap:20px;margin:12px 0}.avatar-row>span{width:60px;font-size:11px}.avatar-set{display:flex;align-items:center;gap:36px;padding:18px;min-width:350px}.avatar-set>span{font-size:11px;width:50px}.avatar-set img{max-width:none}.avatar-proof{overflow:auto}.process details{border-top:1px solid #D8D4CE;padding:18px 0}.process summary{cursor:pointer;display:grid;grid-template-columns:220px 1fr;gap:20px;font-size:12px}.process summary span:first-child{font-weight:650}.process details img{margin-top:24px}.downloads{columns:3;list-style:none;padding:0;line-height:2.4;font-size:12px}.sources{line-height:2.3}.muted{color:#716C70;font-size:12px}footer{padding-top:26px;font-size:12px;max-width:95ch}.native-example{display:flex;align-items:center;gap:20px}.favicon{width:390px;height:106px;display:block;max-width:none}.scroll{overflow:auto}.usage-copy{columns:2;column-gap:50px}.usage-copy p{break-inside:avoid}strong{font-weight:650}@media(max-width:900px){main{padding:25px 18px 50px}.hero{padding:45px 0 28px}.hero-note,.pair,.theme-grid{grid-template-columns:1fr;gap:20px}h2{font-size:32px}.usage-copy{columns:1}.downloads{columns:2}.context-pair{gap:20px}.native-strip{gap:28px}.process summary{grid-template-columns:1fr;gap:5px}.avatar-row{min-width:800px}.width-row{gap:20px}.width-row>span{width:180px}}
.pair>*{min-width:0}.hero-note>*{min-width:0}
</style></head><body><main><header id="proposal"><p class="eyebrow">Red Letter / Soft Pause / Approved direction</p><div class="hero"><img src="wordmark-light.svg" alt="red letter — recommended refined Soft Pause wordmark"></div><div class="hero-note"><div><h1>A considered pause.</h1><p>Newsreader 600, optical size 18. The first r keeps its native stem and exterior curves; a gently oblique, curved opening separates the end of its shoulder. Optical spacing gives the complete name a calmer rhythm.</p></div><div><p>The detached piece includes a short shoulder section, giving it a stronger relationship with the stem. Coral reinforces this drawing. The name remains the main source of recognition.</p><p class="muted">Approved on 2 October 2026. Reader feedback and production integration are deferred. <a href="APPROVAL.md">Approval record</a>.</p><a href="soft-pause-refinement.zip" download>Download artwork, proofs and sources ↗</a></div></div></header><nav aria-label="Review sections"><a href="#compare">Original + refinement</a><a href="#mono">One color + themes</a><a href="#contexts">Applications</a><a href="#small">Actual pixels</a><a href="#process">Iterations</a><a href="#usage">Usage</a><a href="#downloads">Files</a></nav>
<section id="compare"><p class="eyebrow">The drawing changed; the voice remains</p><h2>Beside the starting point.</h2><div class="pair"><div class="tile"><p class="label">ORIGINAL SOFT PAUSE / 610 · 20</p><img src="originals/02-comparison-light.svg" alt="Original Soft Pause"><p>Vertical clipped faces, a short D-like tip and slightly denser lettering. Canvas cropped for a fair comparison; original path geometry retained.</p></div><div class="tile"><p class="label">RECOMMENDED / 600 · 18</p><img src="wordmark-light.svg" alt="Recommended refinement"><p>Curved oblique faces, more arm in the terminal, a modestly lighter typographic color and more air through the paired t letters.</p></div></div><div class="pair" style="margin-top:28px"><div class="tile"><p class="label">RECOMMENDED r–e / ACTUAL VECTOR CROP</p><img src="previews/initial-re.svg" alt="Refined first r beside e"><p>The opening follows the rising shoulder. The two new faces meet the native contours tangentially. The terminal's outer silhouette, stem and serifs stay Newsreader.</p></div><div class="tile"><p class="label">ONE CLOSE ALTERNATIVE / UPRIGHT PAUSE</p><img src="alternatives/upright-wordmark-light.svg" alt="Upright Pause close alternative"><p>A more upright opening keeps a calmer, more neutral pause. The recommendation follows the shoulder's rise more closely. Retained as an exploration alternative, with the same font and spacing.</p><p><a href="alternatives/upright-wordmark-mono.svg" download>Mono SVG</a> · <a href="alternatives/upright-wordmark-light.svg" download>Light SVG</a> · <a href="alternatives/upright-wordmark-dark.svg" download>Dark SVG</a></p></div></div></section>
<section id="mono"><p class="eyebrow">Color supports the construction</p><h2>One shape, three applications.</h2><p class="intro">The single-color version leads the judgment. Light, dark and monochrome exports share identical paths and positioning. On ink, coral has slightly more presence; its area stays restrained.</p><div class="theme-grid">'''+themes+'''</div></section>
<section id="contexts"><p class="eyebrow">Plain backgrounds / actual supplied typography</p><h2>At publication sizes.</h2><p class="intro">The mobile wordmark is 200px wide in a 390px viewport. Newsreader headlines and Manrope controls show how the lettering sits in the established type direction. All copy is illustrative.</p><div class="context-pair"><figure><img src="contexts/mobile-light.png" alt="390px light mobile header"><figcaption class="caption">Light / 390px viewport / 200px wordmark</figcaption></figure><figure><img src="contexts/mobile-dark.png" alt="390px dark mobile header"><figcaption class="caption">Dark / identical logo geometry</figcaption></figure></div><a href="contexts/desktop-masthead.png" target="_blank"><img class="full" loading="lazy" src="contexts/desktop-masthead.png" alt="Desktop masthead at 1440 pixels with a 320px logo"></a><p class="caption">1440px desktop masthead / 320px wordmark / open at full size</p><div class="pair"><div><a href="contexts/shared-article-dark.png" target="_blank"><img class="full" src="contexts/shared-article-dark.png" alt="Dark shared article card"></a><p class="caption">760px shared-article card / 240px wordmark / exact related compact</p></div><div><h3>The sensible lower limit.</h3><p>The name remains legible at 120px, but its custom pause becomes fragile. The proposed minimum is 160px; 200px is preferred for a mobile header. These are visual judgments from the rendered examples, not reader-test results.</p><div class="width-proof">'''+width_rows+'''</div><p class="caption">Native-width PNGs; horizontally scroll on small screens. <a href="iterations/07-widths.png" target="_blank">All themes at the five tested widths</a>.</p></div></div></section>
<section id="small"><p class="eyebrow">Actual pixels, then exact enlargements</p><h2>The compact r stays related.</h2><p class="intro">At 64px and 32px, the compact mark is the wordmark's actual initial. Below 32px, an explicit Newsreader 640/18 treatment strengthens the stem, modestly enlarges the footprint and moves the cut to match the heavier shoulder. At 16px the interruption is a tonal seam; it does not promise a fully empty pixel column.</p>'''+native+'''<p class="caption">First three images: native 64/32/16px PNGs. Final image: that same 16px PNG enlarged 8× with nearest-neighbor sampling. No smoothed redraw replaces the small raster.</p><h3>Square and circular avatars.</h3><p class="intro">The circular application places the corresponding compact artwork at 88%, centered. This gives the corners enough clearance without changing the letter. Each row below shows 64px, 32px and 16px.</p><div class="avatar-proof">'''+avatars+'''</div><div class="scroll"><img class="favicon" src="contexts/favicon-placement.png" alt="A browser tab with the actual 16px monochrome mark"></div><p class="caption">Favicon-style placement / native 16px optical mark.</p><details><summary>Open the complete compact proof and circle check</summary><a href="previews/compact-proof.png" target="_blank"><img class="full" src="previews/compact-proof.png" alt="All native sizes, themes, avatar shapes and nearest-neighbor enlargements"></a><a href="iterations/09-avatar-clearance.png" target="_blank"><img class="full" loading="lazy" src="iterations/09-avatar-clearance.png" alt="Before and after circular-clearance correction"></a></details></section>
<section id="process" class="process"><p class="eyebrow">Eight requested passes, plus one necessary correction</p><h2>A reviewable design trail.</h2><a href="iteration-contact-sheet.png" target="_blank"><img class="full" loading="lazy" src="iteration-contact-sheet.png" alt="Nine major design decisions at comparable type scale"></a><p class="caption"><a href="ITERATIONS.md">Read the short iteration log</a> · <a href="DIAGNOSIS.md">Observations and starting hypotheses</a> · <a href="iteration-contact-sheet.svg" download>Contact sheet SVG</a></p>'''+process+'''</section>
<section id="usage"><p class="eyebrow">Provisional guidance</p><h2>Use the artwork consistently.</h2><div class="usage-copy"><p><strong>Palette.</strong> Letter Coral #FF3962; Printing Ink #242325; Soft Blush #FFDDDD; Editorial Crimson #A32846; Warm Paper #FAF9F6. Only the first r terminal carries coral.</p><p><strong>Clear space.</strong> Leave at least half the lowercase r x-height on all sides of the drawn wordmark. The SVG canvas is tight; this space belongs to its placement.</p><p><strong>Minimum size.</strong> Full name: 160px wide; 200px preferred on mobile. Compact: 16px minimum. Use the small optical version below 32px; the standard resumes at 32px.</p><p><strong>Avatar placement.</strong> Use the supplied square or circular assets. For a circular crop, center the corresponding compact SVG at 88% of the frame. Scale uniformly.</p></div><a href="usage-sheet.png" target="_blank"><img class="full" loading="lazy" src="usage-sheet.png" alt="Usage sheet with clear space, sizes and palette"></a><p class="caption"><a href="usage-sheet.svg" download>Usage SVG</a> · <a href="USAGE.md">Text usage sheet</a></p></section>
<section id="downloads"><p class="eyebrow">Reviewable artwork and lettering source</p><h2>Everything in one local package.</h2><p><a href="soft-pause-refinement.zip" download>Download the complete package ↗</a></p><ul class="downloads">'''+downloads+'''</ul><p class="sources"><a href="wordmark-editable.svg" download>Editable wordmark</a> · <a href="compact-editable.svg" download>Editable standard compact</a> · <a href="compact-16-editable.svg" download>Editable small compact</a><br><a href="fonts/Newsreader.ttf" download>Original Newsreader variable font</a> · <a href="fonts/Newsreader-OFL.txt">Newsreader license</a><br><a href="fonts/Manrope.ttf" download>Original Manrope variable font</a> · <a href="fonts/Manrope-OFL.txt">Manrope license</a><br><a href="fonts/Newsreader-wght600-opsz18.ttf" download>Actual 600/18 static instance</a> · <a href="fonts/Newsreader-wght640-opsz18.ttf" download>Actual 640/18 small instance</a><br><a href="sources/master.json">Master geometry and optical positions</a> · <a href="sources/refine.py">Rebuild source</a> · <a href="verification.json">Export verification</a><br><a href="proposal.png" download>Proposal board PNG</a> · <a href="proposal.svg" download>Proposal board SVG</a> · <a href="README.md">Package guide and rationale</a></p><p class="muted">Final SVGs contain outlined lettering and need no font installation. The editable wordmark embeds its actual font instance, retains editable r contours and live ordinary letters. Editors that ignore SVG font embedding can use the included static font.</p></section>
<footer><p><strong>Approved direction.</strong> The user approved the refined oblique Soft Pause on 2 October 2026. Reader feedback and production integration are deferred. Earlier boards retain their pre-approval labels. No audience recognition results are claimed.</p><p>The originals' lowercase voice, confident lettering, warmth, rounded forms and localized coral remain. Nine saved passes, native raster checks and geometry validation support this refinement. Existing website branding and previous explorations are preserved. No claims of guaranteed accuracy, impartiality or human oversight are part of this identity.</p></footer></main></body></html>'''
    (ROOT/'preview.html').write_text(page)


def check():
    """One runnable check for construction, delivered assets and preserved inputs."""
    themes=('mono','light','dark');summary={}
    for stem in ('wordmark','compact','compact-16','alternatives/upright-wordmark','alternatives/upright-compact'):
        signatures=[]
        for theme in themes:
            tree=ET.parse(ROOT/f'{stem}-{theme}.svg').getroot()
            assert not any(e.tag.endswith(('text','image','clipPath','mask')) for e in tree.iter()),stem
            assert not any(e.get('href') for e in tree.iter()),stem
            geometry=[(e.tag,sorted((k,v) for k,v in e.attrib.items() if k not in ('fill','stroke','aria-label'))) for e in tree.iter() if not e.tag.endswith(('title','desc'))]
            signatures.append(geometry)
        assert signatures[0]==signatures[1]==signatures[2],stem
        summary[stem]='Outlined, no clips or external references; identical theme geometry'
    for theme in themes:
        a=ET.parse(ROOT/f'wordmark-{theme}.svg').getroot();b=ET.parse(ROOT/f'compact-{theme}.svg').getroot()
        paths=lambda tree:{e.get('id'):e.get('d') for e in tree.iter() if e.get('id') in ('r-body','r-terminal')}
        assert paths(a)==paths(b),'Compact must be the exact wordmark initial'
    for cfg in [*CUTS,*POLISH,*MICRO_STUDY,*MICRO_REVIEW,MASTER,SMALL,ALTERNATIVE]:
        shoulder,stem=contours('r',cfg['weight'],cfg['opsz'])
        for tx,bx,terminal in [(cfg['top'],cfg['bottom'],False),(cfg['top']+cfg['gap'],cfg['bottom']+cfg['gap'],True)]:
            ui,li,u0,u1,l0,l1=boundary(shoulder,tx,bx)
            if terminal:
                c=cap(l0[-1],u1[0],mix(l0[-1],l0[-2],-1),mix(u1[0],u1[1],-1),cfg['handle'])
                pairs=[(tuple(c[1][i]-c[0][i] for i in (0,1)),tuple(l0[-1][i]-l0[-2][i] for i in (0,1))),
                       (tuple(c[-1][i]-c[-2][i] for i in (0,1)),tuple(u1[1][i]-u1[0][i] for i in (0,1)))]
            else:
                c=cap(u0[-1],l1[0],mix(u0[-1],u0[-2],-1),mix(l1[0],l1[1],-1),cfg['handle'])
                pairs=[(tuple(c[1][i]-c[0][i] for i in (0,1)),tuple(u0[-1][i]-u0[-2][i] for i in (0,1))),
                       (tuple(c[-1][i]-c[-2][i] for i in (0,1)),tuple(l1[1][i]-l1[0][i] for i in (0,1)))]
            if cfg['handle']:
                for a,b in pairs:
                    assert abs(a[0]*b[1]-a[1]*b[0])<1e-7 and a[0]*b[0]+a[1]*b[1]>0,'Tangent continuity'
    # Check de Casteljau on a known curve, not only against the implementation.
    a,b=split(((0,0),(0,2),(2,2),(2,0)),.5)
    assert a[-1]==b[0]==(1.,1.5)
    for stem in ('wordmark','compact','compact-16'):
        data=(ROOT/f'{stem}-editable.svg').read_text();assert 'data:font/ttf;base64,' in data and '<text' in data
    from PIL import Image
    native={}
    for theme in themes:
        for size in (64,32,16):
            file=f'previews/compact-{theme}-{size}.png';im=Image.open(ROOT/file);assert im.size==(size,size),file;native[file]=list(im.size)
            for shape in ('square','circle'):
                file=f'previews/avatar-{shape}-{theme}-{size}.png';assert Image.open(ROOT/file).size==(size,size),file
        small=Image.open(ROOT/f'previews/compact-{theme}-16.png').convert('RGBA');large=Image.open(ROOT/f'previews/compact-{theme}-16-nearest.png').convert('RGBA')
        assert small.resize((128,128),Image.Resampling.NEAREST).tobytes()==large.tobytes(),'Exact nearest-neighbor raster'
    for p in ROOT.rglob('*.svg'):
        ET.parse(p)
    clearance={}
    for cfg,scale,name in [(MASTER,2.04,'standard'),(SMALL,2.2,'small')]:
        gs=font('Newsreader',cfg['weight'],cfg['opsz']).getGlyphSet();pen=BoundsPen(gs);gs['r'].draw(pen)
        l,b,r,t=pen.bounds;tx=64-(l+r)/40*scale;ty=64+t/40*scale
        radius=0.
        for contour in contours('r',cfg['weight'],cfg['opsz']):
            for s in contour:
                for i in range(101):
                    q=split(s,i/100)[0][-1] if len(s)==4 else mix(s[0],s[-1],i/100)
                    radius=max(radius,math.hypot(q[0]*scale+tx-64,q[1]*scale+ty-64)*.88)
        assert radius<57,'Circular avatar must clear the actual crop'
        clearance[name]=round(64-radius,3)
    html=(ROOT/'preview.html').read_text()
    for target in re.findall(r'(?:href|src)="([^"]+)"',html):
        if target in ('soft-pause-refinement.zip','verification.json'):continue  # Produced after these checks.
        if not target.startswith(('#','http')):assert (ROOT/target).is_file(),target
    preserved=json.loads((ROOT/'sources/preserved-assets.json').read_text());project=ROOT.parents[4]
    checked=0
    for file,digest in preserved.items():
        p=project/file
        assert p.is_file(), 'Missing archived input: '+file
        assert hashlib.sha256(p.read_bytes()).hexdigest()==digest,'Original changed: '+file;checked+=1
    summary.update({'exact_wordmark_initial_in_compact':True,'four_new_face_joins_tangent_continuous':True,'native_png_dimensions':native,'nearest_neighbor_is_exact':True,'circle_radial_clearance_128unit_frame':clearance,'presentation_links_resolve':True,'preserved_existing_files_checked':checked,'reader_recognition':'Requires audience feedback; no reader test claimed'})
    (ROOT/'verification.json').write_text(json.dumps(summary,indent=2)+'\n')
    print(f'Checked final geometry, smooth joins, native rasters, links and {checked} preserved existing files.')


def main():
    pass1();pass2();pass3();pass4();pass5();pass6();pass7();pass8();pass9()
    final_assets();final_boards();presentation()
    subprocess.run(['node',str(ROOT/'sources/render.mjs')],check=True)
    subprocess.run(['node',str(ROOT/'sources/pixels.mjs')],check=True)
    subprocess.run(['node',str(ROOT/'sources/final-pixels.mjs')],check=True)
    check()
    with ZipFile(ROOT/'soft-pause-refinement.zip','w',ZIP_DEFLATED) as archive:
        for p in sorted(ROOT.rglob('*')):
            if p.is_file() and p.suffix!='.zip' and '__pycache__' not in p.parts:archive.write(p,Path('soft-pause-refinement')/p.relative_to(ROOT))
    with ZipFile(ROOT/'soft-pause-refinement.zip') as archive:assert archive.testzip() is None
    print('Packaged all reviewable artwork and sources; ZIP integrity passed.')


if __name__=='__main__':
    check() if '--check' in sys.argv else main()
