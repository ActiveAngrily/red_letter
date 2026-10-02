"""Build four separate Editorial Break drafts from the supplied font outlines."""
import base64
import hashlib
import io
import json
import re
import shutil
import subprocess
import sys
import textwrap
from html import escape
from pathlib import Path
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parent
PROJECT = ROOT.parents[1] / 'references/legacy-identity'
sys.path.insert(0, str(ROOT.parent / '02-five-directions'))
import draw
from draw import font, kerning, text_path, label, svg, recolor, INK, CORAL, BLUSH, CRIMSON, PAPER
from fontTools.pens.boundsPen import BoundsPen

NEUTRAL, LINE = '#EEECE8', '#D8D4CE'
NOTES = [
    dict(name='Open Joint', direction='Refined Editorial Break', weight=650, opsz=24,
         premise='A quieter weight and a clearer open joint give the title-case masthead its signature.',
         detail='The R retains its bowl and upright. A 4-unit opening separates the curved coral leg; closer R–e spacing keeps the custom initial in the reading rhythm.',
         heritage='Carries the originals’ decisive coral accent into the letter itself. The single-line serif structure develops the existing Editorial Break concept.',
         strengths=['The full name leads, with no companion symbol to explain.', 'The open joint remains visible when the leg is printed in the same color as the body.'],
         questions=['Is the cut memorable enough to distinguish the masthead within the serif news category?', 'Should the curved leg become straighter, or does its warmth belong to the name?'],
         small='64/32px use the masthead R. At 16px, Newsreader 700/opsz 18, a wider opening and larger optical footprint preserve the bowl and leg.'),
    dict(name='Soft Pause', direction='Lowercase editorial rhythm', weight=610, opsz=20,
         premise='Lowercase lettering makes the name conversational; a detached r terminal supplies the pause.',
         detail='Only the first r is modified. Its rounded shoulder terminal carries coral, separated by a narrow vertical opening. An actual word space keeps “red letter” immediately readable.',
         heritage='Retains the originals’ lowercase voice and localized coral contrast. The round terminal is a typographic echo of their round shapes, without introducing a badge.',
         strengths=['A softer reading rhythm for a publication browsed casually on mobile.', 'The compact r repeats the exact terminal idea from the wordmark.'],
         questions=['Does the detached terminal read as a deliberate r detail rather than a nearby dot?', 'Does the lowercase voice carry enough authority for the publication’s masthead?'],
         small='64/32px use the wordmark r. At 16px, Newsreader 700/opsz 14 and a wider terminal separation compensate for the lowercase shoulder’s small scale.'),
    dict(name='Stepped Edition', direction='Stacked masthead', weight=640, opsz=18,
         premise='Red sits above the right edge of Letter, creating a compact, stepped publishing signature.',
         detail='Both lines keep the same type size. Optical right alignment and an open interval between the lines replace the originals’ dense overlap; the upper R retains a coral detached leg.',
         heritage='Directly retains the offset two-line silhouette of logo_light.svg and both logofull assets: the short upper word moves right, and the longer lower word anchors the left.',
         strengths=['The staggered silhouette is a visible connection to the earlier full logos.', 'Two lines give the name a strong shape on a shared article card.'],
         questions=['The mobile header needs more height: is that acceptable for the publication?', 'Does the stepped RL compact mark remain clear at 32px?'],
         small='64/32px show a stepped RL derived from the two lines. At 16px, drop the L and use the same open R as a deliberate favicon simplification.'),
    dict(name='Counterpoint', direction='Heritage connection', weight=650, opsz=24,
         premise='The inherited overlapping circles become the first letter’s setting, rather than a separate emblem.',
         detail='A larger lower-left disc overlaps a smaller upper-right coral disc. The open R is knocked out through both, and “ed Letter” continues on the same baseline. The leg is a negative shape, so the circular silhouette carries the coral.',
         heritage='Retains the size hierarchy, diagonal offset and frontmost coral circle of logo_redletter/logo-light.svg and logo-dark.svg. The inset R connects that geometry to the publication’s name; a smaller coral disc keeps its emphasis restrained.',
         strengths=['The clearest link to the original two-circle compact symbol.', 'The compact version is the actual circle-and-R construction from the wordmark.'],
         questions=['Does the reversed first letter read as part of “Red” quickly enough?', 'In one color, the overlap becomes a lobed silhouette; is that distinctive enough?', 'The circle has more visual weight than the other initials and needs optical balancing.'],
         small='64/32px keep the wordmark’s two-circle inset R. At 16px, the R uses Newsreader 700/opsz 18 with a wider opening; the inherited circle geometry stays fixed.'),
]


def rect(x, y, w, h, color, radius=0, stroke=None):
    border = f' stroke="{stroke}" stroke-width="1"' if stroke else ''
    return f'<rect x="{x:g}" y="{y:g}" width="{w:g}" height="{h:g}" rx="{radius:g}" fill="{color}"{border}/>'


def glyph(char, weight, opsz, editable=False, color=INK):
    if editable:
        return f'<text x="0" y="70" font-size="100" font-family="Newsreader-{weight}-{opsz}" fill="{color}">{escape(char)}</text>'
    path, _ = text_path(char, 0, 70, 100, 'Newsreader', weight, color, optical_size=opsz)
    return path


def advance(char, weight, opsz):
    face = font('Newsreader', weight, opsz)
    return face['hmtx'][face.getBestCmap()[ord(char)]][0] / 20


def lettering(text, weight, opsz, editable=False):
    """Use the existing GPOS helper, with small optical pair adjustments."""
    face = font('Newsreader', weight, opsz)
    names = [face.getBestCmap()[ord(c)] for c in text]
    x, paths = 0, []
    optical = {'Re': -1.5, 'ed': -.3, 'Le': -1.0, 'et': -.35, 'tt': -.45, 'te': -.25, 'r ': -.5, 'd ': -1.0, ' L': -.4}
    for i, char in enumerate(text):
        if char != ' ':
            paths.append(f'<g transform="translate({x:.3f} 0)">{glyph(char, weight, opsz, editable)}</g>')
        x += advance(char, weight, opsz)
        if i + 1 < len(text):
            x += kerning(face, names[i], names[i + 1]) / 20 + optical.get(text[i:i + 2], 0)
    return ''.join(paths), x


def open_r(weight, opsz, prefix, editable=False, micro=False):
    # The opening is real transparent vector space, never a background-colored cover.
    face = font('Newsreader', weight, opsz)
    gs, name = face.getGlyphSet(), face.getBestCmap()[ord('R')]
    pen = BoundsPen(gs)
    gs[name].draw(pen)
    stem = pen.bounds[0] / 20 + (22 if not micro else 23)
    edge = 36.1 if opsz != 18 else 36.55
    gap = 5.8 if micro else 4.0
    boundary = stem + 5.8
    outline = ET.fromstring(glyph('R', weight, opsz))
    contours = [c for c in re.split(r'(?=M)', outline.get('d')) if c]
    assert len(contours) == 2, 'Newsreader R must have separate bowl/leg and upright contours'
    contour_paths = [f'<path transform="{outline.get("transform")}" d="{c}"/>' for c in contours]
    defs = f'<defs><clipPath id="{prefix}-bowl">{contour_paths[0]}</clipPath><clipPath id="{prefix}-upright">{contour_paths[1]}</clipPath><clipPath id="{prefix}-body"><path d="M-5 -10H130V{edge}H{boundary:.3f}V110H-5Z"/></clipPath><clipPath id="{prefix}-leg"><path d="M{boundary + 1.2:.3f} {edge + gap}H130V110H{boundary + 1.2:.3f}Z"/></clipPath></defs>'
    # Isolate the bowl/leg contour so the cut cannot shave or recolor the upright's serif.
    return defs + f'<g clip-path="url(#{prefix}-bowl)"><g clip-path="url(#{prefix}-body)">{glyph("R", weight, opsz, editable)}</g><g clip-path="url(#{prefix}-leg)">{glyph("R", weight, opsz, editable, CORAL)}</g></g><g clip-path="url(#{prefix}-upright)">{glyph("R", weight, opsz, editable)}</g>'


def paused_r(weight, opsz, prefix, editable=False, micro=False):
    body_edge, terminal = (29.3, 32.0) if not micro else (28.5, 32.3)
    defs = f'<defs><clipPath id="{prefix}-body"><path d="M-5 -10H{body_edge}V110H-5Z"/></clipPath><clipPath id="{prefix}-tip"><path d="M{terminal} -10H130V110H{terminal}Z"/></clipPath></defs>'
    return defs + f'<g clip-path="url(#{prefix}-body)">{glyph("r", weight, opsz, editable)}</g><g clip-path="url(#{prefix}-tip)">{glyph("r", weight, opsz, editable, CORAL)}</g>'


def counterpoint(prefix, editable=False, micro=False):
    weight, opsz = (700, 18) if micro else (650, 24)
    cut = recolor(svg(open_r(weight, opsz, prefix + '-r', editable, micro), 100, 100), 'mono')
    tree = ET.fromstring(cut)
    inner = ''.join(ET.tostring(c, encoding='unicode') for c in tree).replace(f'fill="{INK}"', 'fill="#000000"')
    # A luminance mask keeps the R genuinely transparent in every theme.
    mask = f'<defs><mask id="{prefix}-knockout" maskUnits="userSpaceOnUse" x="-5" y="-5" width="125" height="125"><rect x="-5" y="-5" width="125" height="125" fill="white"/><g transform="translate(20 13)">{inner}</g></mask></defs>'
    return mask + f'<g mask="url(#{prefix}-knockout)"><circle cx="48" cy="58" r="48" fill="{INK}"/><circle cx="80" cy="30" r="30" fill="{CORAL}"/></g>'


def artwork(number, editable=False):
    note, prefix = NOTES[number - 1], f'd{number}'
    w, o = note['weight'], note['opsz']
    if number == 1:
        full, width = lettering('Red Letter', w, o, editable)
        tail = full[full.index('</g>') + 4:]
        return open_r(w, o, prefix, editable) + tail, (-2, -4, width + 4, 81)
    if number == 2:
        full, width = lettering('red letter', w, o, editable)
        tail = full[full.index('</g>') + 4:]
        return paused_r(w, o, prefix, editable) + tail, (-2, -4, width + 4, 81)
    if number == 3:
        upper, width_r = lettering('Red', w, o, editable)
        lower, width_l = lettering('Letter', w, o, editable)
        upper = open_r(w, o, prefix, editable) + upper[upper.index('</g>') + 4:]
        # Optical alignment: the d's serif sits slightly beyond the r's round terminal.
        offset = width_l - width_r - 1.5
        body = f'<g transform="translate({offset:.3f} 0)">{upper}</g><g transform="translate(0 76)">{lower}</g>'
        return body, (-2, -4, width_l + 5, 157)
    tail, width = lettering('ed Letter', w, o, editable)
    return counterpoint(prefix, editable) + f'<g transform="translate(106 13)">{tail}</g>', (-4, -4, width + 114, 114)


def compact(number, editable=False, micro=False):
    prefix = f'compact-{number}-{"micro" if micro else "standard"}'
    if number == 2:
        w, o = (700, 14) if micro else (610, 20)
        s = 2.12
        return f'<g transform="translate(16 -31) scale({s})">{paused_r(w, o, prefix, editable, micro)}</g>'
    if number == 3 and not micro:
        r = open_r(640, 18, prefix, editable)
        return f'<g transform="translate(62 3) scale(.84)">{r}</g><g transform="translate(21 64) scale(.84)">{glyph("L", 640, 18, editable)}</g>'
    if number == 4:
        return f'<g transform="translate(5 7) scale(1.06)">{counterpoint(prefix, editable, micro)}</g>'
    note = NOTES[number - 1]
    w, o = (700, 18) if micro else (note['weight'], note['opsz'])
    return f'<g transform="translate(10 5) scale({1.55 if micro else 1.51})">{open_r(w, o, prefix, editable, micro)}</g>'


def document(body, box, title):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{" ".join(f"{n:.3f}" for n in box)}" role="img" aria-label="{escape(title)}"><title>{escape(title)}</title>{body}</svg>'


def embedded_fonts(source):
    tree = ET.fromstring(source)
    families = {e.get('font-family') for e in tree.iter() if e.tag.endswith('text')}
    styles = []
    for family in sorted(families):
        _, weight, opsz = family.split('-')
        stream = io.BytesIO()
        font('Newsreader', int(weight), int(opsz)).save(stream)
        data = base64.b64encode(stream.getvalue()).decode()
        styles.append(f"@font-face{{font-family:'{family}';src:url(data:font/ttf;base64,{data}) format('truetype')}}")
    return source.replace('</title>', '</title><style>' + ''.join(styles) + '</style>', 1)


def place(file, x, y, width, height):
    tree = ET.parse(ROOT / file).getroot()
    for e in tree.iter():
        e.tag = e.tag.removeprefix(draw.NS)
    prefix = re.sub(r'[^a-zA-Z0-9]', '-', f'{file}-{x}-{y}-')
    ids = {e.get('id'): prefix + e.get('id') for e in tree.iter() if e.get('id')}
    for e in tree.iter():
        for k, v in list(e.attrib.items()):
            if k == 'id':
                e.set(k, ids[v])
            else:
                for old, new in ids.items():
                    v = v.replace(f'url(#{old})', f'url(#{new})')
                e.set(k, v)
    body = ''.join(ET.tostring(e, encoding='unicode') for e in tree if e.tag not in ('title', 'desc'))
    return f'<svg x="{x}" y="{y}" width="{width}" height="{height}" viewBox="{tree.get("viewBox")}">{body}</svg>'


def wrap(text, x, y, width=95, size=14, color=INK):
    return ''.join(label(line, x, y + i * (size + 7), size, color, weight=450) for i, line in enumerate(textwrap.wrap(text, width)))


def strip(number, theme, x, y):
    fg = BLUSH if theme == 'dark' else INK
    body = ''
    for size, offset in [(64, 0), (32, 112), (16, 192)]:
        suffix = '-16' if size == 16 else ''
        body += place(f'{number:02}-icon{suffix}-{theme}.svg', x + offset, y + 64 - size, size, size)
        body += label(f'{size}px', x + offset, y + 88, 11, fg, weight=500)
    return body


def mobile(number):
    width, height = 390, 490
    body = [rect(0, 0, width, height, PAPER), label('9:41', 24, 24, 12, weight=650)]
    for i in range(3):
        body.append(rect(22, 69 + i * 5, 17, 1.5, INK))
    box = (70, 37, 250, 92) if number == 3 else (66, 48, 258, 56)
    body.append(place(f'{number:02}-light.svg', *box))
    body += [label('India', 24, 157, 12), label('World', 92, 157, 12), label('Business', 175, 157, 12), label('Tech', 298, 157, 12),
             rect(24, 174, 342, 1, LINE), label('THE DAILY EDITION', 24, 204, 10, CRIMSON, tracking=1.1),
             label('The stories shaping', 23, 258, 34, family='Newsreader', weight=550),
             label('the day ahead.', 23, 300, 34, family='Newsreader', weight=550),
             label('Coverage, connections and useful context.', 24, 337, 13, weight=450),
             label('Illustrative headline · 4 min read', 24, 364, 11, '#686168', weight=450),
             rect(24, 391, 342, 1, INK), label('IN THIS EDITION', 24, 420, 10, tracking=1),
             label('What changes. Why it matters.', 24, 451, 22, family='Newsreader', weight=550)]
    return svg(''.join(body), width, height, f'{NOTES[number-1]["name"]} mobile header — illustrative context')


def article(number):
    body = [rect(0, 0, 760, 398, INK)]
    box = (32, 26, 188, 104) if number == 3 else (32, 30, 285, 62)
    body += [place(f'{number:02}-dark.svg', *box), place(f'{number:02}-icon-dark.svg', 660, 32, 64, 64),
             label('THE BIG PICTURE', 34, 160, 11, CORAL, tracking=1.2),
             label('How a changing city', 31, 226, 49, BLUSH, 'Newsreader', 550),
             label('changes daily life.', 31, 286, 49, BLUSH, 'Newsreader', 550),
             rect(32, 323, 696, 1, '#615158'), label('Illustrative shared article', 34, 365, 12, BLUSH, weight=450),
             label('4 min read', 637, 365, 12, BLUSH, weight=500)]
    return svg(''.join(body), 760, 398, f'{NOTES[number-1]["name"]} shared article card — illustrative headline')


def board(number):
    note, key = NOTES[number - 1], f'{number:02}'
    body = [rect(0, 0, 1440, 1600, NEUTRAL), label(f'{key} / {note["direction"].upper()}', 64, 52, 12, tracking=1.2),
            label(note['name'], 62, 124, 64, family='Newsreader', weight=550), wrap(note['premise'], 64, 170, 115, 15),
            rect(64, 225, 1312, 225, '#FFFFFF'), label('ONE COLOR / OUTLINED WORDMARK', 88, 255, 11, tracking=1),
            place(f'{key}-mono.svg', 160, 272, 1120, 150)]
    for theme, x, bg, fg in [('light', 64, PAPER, INK), ('dark', 732, INK, BLUSH)]:
        body += [rect(x, 474, 644, 204, bg), label(f'{theme.upper()} / IDENTICAL GEOMETRY', x + 24, 507, 11, fg, tracking=1),
                 place(f'{key}-{theme}.svg', x + 42, 523, 560, 131)]
    body += [label('MOBILE HEADER / 390px VIEWPORT', 64, 723, 11, tracking=1), label('SHARED ARTICLE / DARK', 518, 723, 11, tracking=1),
             place(f'{key}-mobile-header.svg', 64, 748, 390, 490), place(f'{key}-article-card.svg', 516, 748, 860, 451),
             label('COMPACT MARK / NATIVE PIXEL SIZES', 64, 1284, 11, tracking=1)]
    for theme, x, bg in [('light', 64, PAPER), ('dark', 513, INK), ('mono', 962, '#FFFFFF')]:
        body += [rect(x, 1304, 414, 149, bg), strip(number, theme, x + 42, 1320)]
    body += [wrap(note['small'], 64, 1492, 138, 12),
             label('Exploratory draft / no selection or production branding change', 64, 1559, 11, CRIMSON, weight=650)]
    (ROOT / f'{key}-board.svg').write_text(svg(''.join(body), 1440, 1600, note['name'] + ' — full draft presentation'))


def comparison():
    body = [rect(0, 0, 1800, 1530, NEUTRAL), label('RED LETTER / EDITORIAL BREAK / FOUR DRAFTS', 64, 57, 13, tracking=1.3),
            label('One interruption. Four expressions.', 62, 137, 70, family='Newsreader', weight=550),
            label('Actual Newsreader lettering · Shared palette · Equal type scale within each column · All directions remain open', 65, 184, 15, weight=450)]
    columns = [('mono', 412, '#FFFFFF', INK, 'ONE COLOR'), ('light', 854, PAPER, INK, 'LIGHT'), ('dark', 1296, INK, BLUSH, 'DARK')]
    for theme, x, bg, fg, title in columns:
        body.append(label(title, x + 20, 231, 11, tracking=1.2))
    for number, note in enumerate(NOTES, 1):
        y = 257 + (number - 1) * 284
        body += [label(f'{number:02}', 65, y + 31, 14, CRIMSON), label(note['name'], 64, y + 75, 32, family='Newsreader', weight=600),
                 wrap(note['direction'], 65, y + 108, 26, 13), wrap(note['premise'], 65, y + 158, 35, 12)]
        for theme, x, bg, fg, title in columns:
            body += [rect(x, y, 416, 260, bg)]
            box = ET.parse(ROOT / f'{number:02}-{theme}.svg').getroot().get('viewBox').split()
            width, height = float(box[2]), float(box[3])
            scale = .76
            body.append(place(f'{number:02}-{theme}.svg', x + (416 - width * scale) / 2, y + 24 + (124 - height * scale) / 2, width * scale, height * scale))
            body.append(strip(number, theme, x + 81, y + 154))
    body += [label('Wordmarks share a 76px em. The stacked draft uses two equal-size lines; the circular setting adds height around its initial.', 65, 1431, 13, weight=450),
             label('Compact examples: 64px / 32px / 16px. The 16px variants use the stated optical simplifications.', 65, 1459, 13, weight=450),
             label('Drafts for discussion / nothing has been selected', 65, 1494, 11, CRIMSON, weight=650)]
    (ROOT / 'comparison.svg').write_text(svg(''.join(body), 1800, 1530, 'Four Editorial Break logo drafts in one color, light and dark'))


def references():
    files = ['public/logo_light.svg', 'public/logo_redletter/logo-light.svg', 'public/logo_redletter/logofull-light.svg',
             'public/logo_dark.svg', 'public/logo_redletter/logo-dark.svg', 'public/logo_redletter/logofull-dark.svg']
    body = [rect(0, 0, 1380, 1080, NEUTRAL), label('ORIGINAL REFERENCES / ALL SIX SUPPLIED ASSETS', 24, 42, 14, tracking=1)]
    provenance = {}
    for i, source in enumerate(files):
        x, y, dark = (i % 3) * 460, 70 + (i // 3) * 480, i >= 3
        bg, fg = (INK, BLUSH) if dark else (PAPER, INK)
        body += [rect(x, y, 460, 480, bg), label(source, x + 20, y + 28, 11, fg, weight=500)]
        tree = ET.parse(PROJECT / source.removeprefix('public/')).getroot()
        for e in tree.iter():
            e.tag = e.tag.removeprefix(draw.NS)
        ids = {e.get('id'): f'ref-{i}-' + e.get('id') for e in tree.iter() if e.get('id')}
        for e in tree.iter():
            for k, v in list(e.attrib.items()):
                if k == 'id':
                    e.set(k, ids[v])
                else:
                    for old, new in ids.items():
                        v = v.replace(f'url(#{old})', f'url(#{new})')
                    e.set(k, v)
        inner = ''.join(ET.tostring(c, encoding='unicode') for c in tree)
        body.append(f'<svg x="{x+20}" y="{y+44}" width="420" height="420" viewBox="{tree.get("viewBox")}">{inner}</svg>')
        provenance[source] = hashlib.sha256((PROJECT / source.removeprefix('public/')).read_bytes()).hexdigest()
    (ROOT / 'references.svg').write_text(svg(''.join(body), 1380, 1080, 'All six original Red Letter logo references'))
    (ROOT / 'references.json').write_text(json.dumps(provenance, indent=2) + '\n')


def presentation():
    sections, navigation, cards = [], [], []
    for number, note in enumerate(NOTES, 1):
        key = f'{number:02}'
        navigation.append(f'<a href="#draft-{key}">{key} {note["name"]}</a>')
        cards.append(f'<a class="draft-link" href="#draft-{key}"><span>{key} / {escape(note["name"])}</span><div class="logo-stage"><img data-key="{key}" src="{key}-light.svg" alt="Red Letter — {escape(note["name"])}"></div><p>{escape(note["premise"])}</p></a>')
        strengths = ''.join(f'<li>{escape(s)}</li>' for s in note['strengths'])
        questions = ''.join(f'<li>{escape(s)}</li>' for s in note['questions'])
        downloads = ' · '.join(f'<a href="{key}-{theme}.svg" download>{theme} SVG</a>' for theme in ('mono', 'light', 'dark'))
        icons = ' · '.join(f'<a href="{key}-icon-{theme}.svg" download>{theme} compact</a>' for theme in ('mono', 'light', 'dark'))
        micro = ' · '.join(f'<a href="{key}-icon-16-{theme}.svg" download>16px {theme}</a>' for theme in ('mono', 'light', 'dark'))
        sizes = ''.join(f'<figure><img src="{key}-icon-light-{size}.png" width="{size}" height="{size}" alt="{note["name"]} at {size}px"><figcaption>{size}px</figcaption></figure>' for size in (64, 32, 16))
        sections.append(f'''<section class="draft" id="draft-{key}"><div class="draft-heading"><p class="eyebrow">{key} / {escape(note['direction'])}</p><h2>{note['name']}</h2></div><div class="draft-detail"><a class="board-link" href="{key}-board.png" target="_blank"><img src="{key}-board.png" alt="{note['name']}: monochrome, light, dark, mobile header, article card and small-size examples" loading="lazy"></a><aside><h3>Design premise</h3><p>{escape(note['premise'])}</p><h3>The interruption</h3><p>{escape(note['detail'])}</p><h3>Connection to the originals</h3><p>{escape(note['heritage'])}</p><h3>Lettering</h3><p>Newsreader {note['weight']}, optical size {note['opsz']}. Manrope supports the presentation and sample UI. These logo settings remain exploratory.</p><h3>Strengths</h3><ul>{strengths}</ul><h3>Open design questions</h3><ul>{questions}</ul><h3>Small-size decision</h3><p>{escape(note['small'])}</p><div class="actual-sizes">{sizes}</div><h3>Artwork &amp; editable source</h3><p class="downloads">{downloads}<br>{icons}<br>{micro}<br><a href="{key}-editable.svg" download>Editable lettering SVG</a> · <a href="{key}-icon-editable.svg" download>Editable compact SVG</a><br><a href="{key}-mobile-header.svg" download>Mobile-header SVG</a> · <a href="{key}-article-card.svg" download>Article-card SVG</a><br><a href="{key}-board.png" download>Board PNG</a> · <a href="{key}-board.svg" download>Board SVG</a></p></aside></div></section>''')
    rows = ''.join(f'<tr><th scope="row">{n["name"]}</th><td>{n["direction"]}</td><td>{escape(n["heritage"])}</td><td>{escape(n["questions"][0])}</td></tr>' for n in NOTES)
    html = '''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Red Letter — Editorial Break drafts</title><style>
@font-face{font-family:Newsreader;src:url(fonts/Newsreader.ttf);font-weight:200 800;font-display:swap}@font-face{font-family:Manrope;src:url(fonts/Manrope.ttf);font-weight:200 800;font-display:swap}
*{box-sizing:border-box}html{scroll-behavior:smooth}body{margin:0;background:#EEECE8;color:#242325;font:15px/1.65 Manrope,Arial,sans-serif}main{max-width:1540px;margin:auto;padding:48px 40px 64px}h1,h2{font-family:Newsreader,Georgia,serif;font-weight:550;line-height:1.04}h1{font-size:clamp(42px,6vw,82px);max-width:1000px;margin:20px 0 24px}h2{font-size:48px;margin:12px 0 26px}.eyebrow{font-size:11px;font-weight:700;letter-spacing:.14em;text-transform:uppercase;color:#A32846}header>p:not(.eyebrow){max-width:78ch}a{color:inherit;text-underline-offset:4px}a:hover{color:#A32846}a:focus-visible,button:focus-visible{outline:3px solid #A32846;outline-offset:5px}nav{display:flex;flex-wrap:wrap;gap:12px 30px;border-top:1px solid #D0CBC5;margin-top:30px;padding:20px 0}nav a{font-size:12px}.controls{display:flex;gap:8px;align-items:center;margin:20px 0}.controls>span{margin-right:14px;font-size:12px}button{font:600 12px Manrope,sans-serif;border:1px solid #B4ADA7;padding:10px 16px;background:transparent;color:#242325;cursor:pointer}button[aria-pressed=true]{background:#242325;color:#FAF9F6;border-color:#242325}.live-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px}.draft-link{padding:24px;background:#FAF9F6;text-decoration:none;display:block;border:1px solid #D5CFC9;color:#242325}.draft-link>span{font-size:12px;font-weight:650}.draft-link p{font-size:13px;max-width:56ch;margin-bottom:0}.logo-stage{height:178px;display:flex;align-items:center;justify-content:center;overflow:hidden}.logo-stage img{height:121px;width:100%;object-fit:contain}.live-grid[data-theme=dark] .logo-stage{background:#242325}.live-grid[data-theme=mono] .logo-stage{background:#FFFFFF}.sheet{margin:46px 0}.sheet img,.board-link img{display:block;width:100%;height:auto}.sheet>p{font-size:12px;color:#5D565E}.draft{border-top:1px solid #CFC9C1;padding:34px 0;scroll-margin-top:16px}.draft-detail{display:grid;grid-template-columns:minmax(0,1.8fr) minmax(270px,1fr);gap:36px}.draft-detail aside{padding:0 8px}.draft-detail h3{font-size:12px;margin:24px 0 8px}.draft-detail h3:first-child{margin-top:0}.draft-detail p,.draft-detail li{font-size:13px}.draft-detail ul{padding-left:18px}.downloads{line-height:2.2}.actual-sizes{display:flex;align-items:end;gap:40px;padding:24px;background:#FAF9F6}.actual-sizes figure{margin:0}.actual-sizes img{display:block}.actual-sizes figcaption{font-size:11px;margin-top:10px}.table-scroll{overflow:auto}table{border-collapse:collapse;width:100%;min-width:720px;font-size:13px}th,td{text-align:left;vertical-align:top;padding:16px 20px 16px 0;border-bottom:1px solid #CCC7C0}thead th{font-size:11px;text-transform:uppercase;letter-spacing:.08em}.reference{margin:34px 0}.reference summary{cursor:pointer;font-size:13px;text-decoration:underline;text-underline-offset:4px}.reference img{width:100%;height:auto;margin-top:20px}.proof{display:block;max-width:100%;height:auto}footer{border-top:1px solid #CFC9C1;margin-top:30px;padding-top:24px;font-size:12px;color:#5D565E}@media(max-width:850px){main{padding:28px 18px}.live-grid,.draft-detail{grid-template-columns:1fr}.logo-stage{height:150px}.logo-stage img{height:108px}.draft-detail{gap:24px}.draft-detail aside{padding:0}.controls{flex-wrap:wrap}.controls>span{flex-basis:100%}h2{font-size:38px}}@media(prefers-reduced-motion:reduce){html{scroll-behavior:auto}}
</style></head><body><main><header><p class="eyebrow">Red Letter / Logo exploration / Editorial Break</p><h1>One interruption.<br>Four expressions.</h1><p>Four distinct Newsreader drafts: a refined initial, a lowercase pause, a stepped masthead and a circle-based heritage connection. Each keeps the name prominent and gives its compact mark a feature from the lettering.</p><p class="eyebrow">Exploratory artwork / all four remain open</p><p><a href="editorial-break-drafts.zip" download>Download all artwork and editable sources ↗</a></p></header><nav aria-label="Drafts">''' + ''.join(navigation) + '''</nav><div class="controls" role="group" aria-label="Wordmark preview theme"><span>Compare the wordmarks</span><button type="button" data-theme="light" aria-pressed="true">Light</button><button type="button" data-theme="dark" aria-pressed="false">Dark</button><button type="button" data-theme="mono" aria-pressed="false">One color</button></div><div class="live-grid" data-theme="light">''' + ''.join(cards) + '''</div><section class="sheet" aria-label="Neutral comparison sheet"><a href="comparison.png" target="_blank"><img src="comparison.png" alt="Four logo drafts, each shown in one color, light and dark at a common type scale"></a><p>The comparison sheet uses a common type scale. Open it at full size for native 64px, 32px and 16px checks. SVG previews and PNG exports come from the same vector artwork.</p><p><a href="comparison.svg" download>Comparison SVG</a> · <a href="comparison.png" download>Comparison PNG</a></p></section>''' + ''.join(sections) + '''<section class="draft" aria-label="Concise design comparison"><p class="eyebrow">What each draft carries forward</p><div class="table-scroll"><table><thead><tr><th>Draft</th><th>Development</th><th>Original connection</th><th>Next refinement</th></tr></thead><tbody>''' + rows + '''</tbody></table></div></section><section class="draft"><h2>The 16px reality check.</h2><p>The first three columns are native-size PNGs. The final column enlarges the 16px raster with nearest-neighbor sampling, so the pixel structure stays visible.</p><img class="proof" src="small-size-proof.png" alt="All four compact designs shown at 64, 32 and 16 pixels in light, dark and monochrome, plus enlarged 16px rasters"><p><a href="small-size-proof.png" download>Download pixel proof</a></p></section><details class="reference"><summary>Original references — all six supplied SVGs</summary><img src="references.png" alt="The six original logos: offset lowercase mastheads and two overlapping discs in light and dark"><p>The stepped silhouette and the smaller upper-right coral circle are the two explicit heritage links. The original assets remain unchanged.</p></details><footer>Newsreader and Manrope are the established website type direction; logo lettering, weights, cuts and layouts remain draft choices. Outlined artwork needs no installed fonts. Editable sources embed real static Newsreader instances; both original fonts and licenses are included. Article copy is illustrative. No guarantee of accuracy, impartiality or human oversight is implied. No production asset has been replaced.</footer></main><script>
const grid=document.querySelector('.live-grid');
document.querySelectorAll('button[data-theme]').forEach(button=>button.addEventListener('click',()=>{const theme=button.dataset.theme;grid.dataset.theme=theme;grid.querySelectorAll('img[data-key]').forEach(img=>img.src=`${img.dataset.key}-${theme}.svg`);document.querySelectorAll('button[data-theme]').forEach(b=>b.setAttribute('aria-pressed',String(b===button)))}));
</script></body></html>'''
    (ROOT / 'preview.html').write_text(html)


def check():
    """One runnable check: outline-only exports, local links and shared theme geometry."""
    for number in range(1, 5):
        for stem in (f'{number:02}', f'{number:02}-icon', f'{number:02}-icon-16'):
            signatures = []
            for theme in ('light', 'dark', 'mono'):
                tree = ET.parse(ROOT / f'{stem}-{theme}.svg').getroot()
                assert not any(e.tag.endswith('text') or e.tag.endswith('image') for e in tree.iter())
                assert not any('http' in e.get('href', '') for e in tree.iter())
                geometry = [(e.tag, sorted((k,v) for k,v in e.attrib.items() if k not in ('fill','stroke','aria-label'))) for e in tree.iter() if not e.tag.endswith('title')]
                signatures.append(geometry)
            assert signatures[0] == signatures[1] == signatures[2], stem
        tree = ET.parse(ROOT / f'{number:02}-editable.svg').getroot()
        assert any(e.tag.endswith('text') for e in tree.iter())
        assert 'data:font/ttf;base64,' in (ROOT / f'{number:02}-editable.svg').read_text()
    html = (ROOT / 'preview.html').read_text()
    for target in re.findall(r'(?:src|href)="([^"]+)"', html):
        if not target.startswith(('#', 'http')):
            assert (ROOT / target).is_file(), target
    refs = json.loads((ROOT / 'references.json').read_text())
    for source, digest in refs.items():
        assert hashlib.sha256((PROJECT / source.removeprefix('public/')).read_bytes()).hexdigest() == digest
    print('Checked: outlined lettering, embedded editable fonts, shared theme geometry, presentation links and preserved originals.')


def main():
    (ROOT / 'fonts').mkdir(exist_ok=True)
    for p in (ROOT.parents[2] / 'fonts').iterdir():
        if p.is_file():
            shutil.copy2(p, ROOT / 'fonts' / p.name)
    for number, note in enumerate(NOTES, 1):
        key = f'{number:02}'
        body, box = artwork(number)
        main_source = document(body, box, f'Red Letter — {note["name"]}')
        for stem, source in [(key, main_source), (key + '-icon', document(compact(number), (0,0,128,128), note['name'] + ' compact')), (key + '-icon-16', document(compact(number, micro=True), (0,0,128,128), note['name'] + ' optical 16px compact'))]:
            for theme in ('light', 'dark', 'mono'):
                (ROOT / f'{stem}-{theme}.svg').write_text(recolor(source, theme))
        live, box = artwork(number, editable=True)
        (ROOT / f'{key}-editable.svg').write_text(embedded_fonts(document(live, box, note['name'] + ' — editable lettering')))
        (ROOT / f'{key}-icon-editable.svg').write_text(embedded_fonts(document(compact(number, editable=True), (0,0,128,128), note['name'] + ' — editable compact')))
        (ROOT / f'{key}-notes.json').write_text(json.dumps(note, indent=2) + '\n')
        (ROOT / f'{key}-mobile-header.svg').write_text(mobile(number))
        (ROOT / f'{key}-article-card.svg').write_text(article(number))
        board(number)
    comparison()
    references()
    presentation()
    subprocess.run(['node', str(ROOT / 'render.mjs')], check=True)
    # Include the complete reviewable package; do not add the archive to itself.
    from zipfile import ZipFile, ZIP_DEFLATED
    with ZipFile(ROOT / 'editorial-break-drafts.zip', 'w', ZIP_DEFLATED) as archive:
        for p in sorted(ROOT.rglob('*')):
            if p.is_file() and p.suffix != '.zip' and '__pycache__' not in p.parts:
                archive.write(p, p.relative_to(ROOT))
    check()


if __name__ == '__main__':
    check() if '--check' in sys.argv else main()
