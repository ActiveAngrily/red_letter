"""Outline the supplied typefaces and compose the logo exploration artwork."""
from functools import lru_cache
from pathlib import Path
from html import escape
import json
from xml.etree import ElementTree as ET
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

ROOT = Path(__file__).resolve().parent
FONTS = ROOT.parents[2] / 'fonts'
INK, CORAL, BLUSH, CRIMSON, PAPER = '#242325', '#FF3962', '#FFDDDD', '#A32846', '#FAF9F6'
NS = '{http://www.w3.org/2000/svg}'


@lru_cache(maxsize=None)
def font(family, weight=600, optical_size=72):
    face = TTFont(FONTS / f'{family}.ttf')
    axes = {'wght': float(weight)}
    if family == 'Newsreader':
        axes['opsz'] = float(optical_size)
    return instantiateVariableFont(face, axes, inplace=True)


def kerning(face, left, right):
    adjustment = 0
    for lookup in face['GPOS'].table.LookupList.Lookup:
        if lookup.LookupType != 2:
            continue
        for sub in lookup.SubTable:
            if left not in sub.Coverage.glyphs:
                continue
            if sub.Format == 1:
                index = sub.Coverage.glyphs.index(left)
                for pair in sub.PairSet[index].PairValueRecord:
                    if pair.SecondGlyph == right:
                        adjustment += getattr(pair.Value1, 'XAdvance', 0) or 0
            elif sub.Format == 2:
                first = sub.ClassDef1.classDefs.get(left, 0)
                second = sub.ClassDef2.classDefs.get(right, 0)
                value = sub.Class1Record[first].Class2Record[second].Value1
                adjustment += getattr(value, 'XAdvance', 0) or 0
    return adjustment


def text_path(text, x, y, size, family='Manrope', weight=500,
              color=INK, tracking=0, anchor='start', optical_size=72):
    face = font(family, weight, optical_size)
    glyphs, cmap = face.getGlyphSet(), face.getBestCmap()
    pen, cursor = SVGPathPen(glyphs), 0
    names = [cmap[ord(character)] for character in text]
    scale = float(size) / face['head'].unitsPerEm
    for index, name in enumerate(names):
        glyphs[name].draw(TransformPen(pen, (1, 0, 0, 1, cursor, 0)))
        cursor += face['hmtx'][name][0]
        if index + 1 < len(names):
            cursor += kerning(face, name, names[index + 1]) + float(tracking) / scale
    advance = cursor * scale
    offset = advance / 2 if anchor == 'middle' else advance if anchor == 'end' else 0
    return (f'<path fill="{color}" transform="translate({float(x)-offset:g} {float(y):g}) '
            f'scale({scale:g} {-scale:g})" d="{pen.getCommands()}"/>'), advance


def svg(body, width, height, title='Red Letter logo exploration'):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" '
            f'role="img" aria-label="{escape(title, quote=True)}"><title>{escape(title)}</title>'
            f'{body}</svg>')


def outlined(source):
    root = ET.fromstring(source)
    for element in root.iter():
        element.tag = element.tag.removeprefix(NS)
    for parent in list(root.iter()):
        for index, element in enumerate(list(parent)):
            if element.tag != 'text':
                continue
            attributes = element.attrib
            size = float(attributes.get('font-size', 100))
            family = attributes.get('font-family', 'Manrope').split(',')[0].strip('"\' ')
            drawing, _ = text_path(''.join(element.itertext()), attributes.get('x', 0),
                attributes.get('y', 0), size, family, float(attributes.get('font-weight', 600)),
                attributes.get('fill', INK), attributes.get('letter-spacing', 0),
                attributes.get('text-anchor', 'start'), float(attributes.get('data-opsz', 72)))
            path = ET.fromstring(drawing)
            for key in ('id', 'opacity', 'clip-path', 'mask'):
                if key in attributes:
                    path.set(key, attributes[key])
            if 'transform' in attributes:
                path.set('transform', attributes['transform'] + ' ' + path.get('transform'))
            parent.remove(element)
            parent.insert(index, path)
    root.set('xmlns', 'http://www.w3.org/2000/svg')
    return ET.tostring(root, encoding='unicode')


def recolor(source, theme):
    root = ET.fromstring(source)
    replacements = {INK: BLUSH} if theme == 'dark' else {CORAL: INK, CRIMSON: INK} if theme == 'mono' else {}
    for element in root.iter():
        for attribute in ('fill', 'stroke', 'color'):
            value = element.get(attribute, '').upper()
            if value in replacements:
                element.set(attribute, replacements[value])
    for element in root.iter():
        element.tag = element.tag.removeprefix(NS)
    root.set('xmlns', 'http://www.w3.org/2000/svg')
    return ET.tostring(root, encoding='unicode')


def place(path, x, y, width, height):
    root = ET.parse(path).getroot()
    viewbox = root.get('viewBox')
    bounds_path = ROOT / 'bounds.json'
    if bounds_path.exists() and '-icon-' not in Path(path).name:
        key = Path(path).name[:2] + '-light.svg'
        bounds = json.loads(bounds_path.read_text()).get(key)
        if bounds:
            left, top, wide, high = bounds
            viewbox = f'{left-8} {top-8} {wide+16} {high+16}'
    for element in root.iter():
        element.tag = element.tag.removeprefix(NS)
    prefix = f'{Path(path).stem}-{x}-{y}-'
    ids = {element.get('id'): prefix + element.get('id') for element in root.iter() if element.get('id')}
    for element in root.iter():
        for attribute, value in list(element.attrib.items()):
            if attribute == 'id':
                element.set(attribute, ids[value])
            elif 'url(#' in value:
                for original, replacement in ids.items():
                    value = value.replace(f'url(#{original})', f'url(#{replacement})')
                element.set(attribute, value)
    body = ''.join(ET.tostring(child, encoding='unicode') for child in root if child.tag not in ('title', 'desc'))
    return (f'<svg x="{x}" y="{y}" width="{width}" height="{height}" viewBox="{viewbox}" '
            f'preserveAspectRatio="xMidYMid meet">{body}</svg>')


def label(text, x, y, size=13, color=INK, family='Manrope', weight=600, tracking=0):
    return text_path(text, x, y, size, family, weight, color, tracking)[0]
