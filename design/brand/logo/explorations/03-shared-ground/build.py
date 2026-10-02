"""Produce the five draft identities and their editorial context presentation."""
import base64
import io
import json
import subprocess
import textwrap
from html import escape
from pathlib import Path
from xml.etree import ElementTree as ET
from draw import ROOT, NS, INK, CORAL, BLUSH, CRIMSON, PAPER, font, outlined, recolor, svg, place, label


def prepare():
    for number in range(1, 6):
        key = f'{number:02}'
        for kind in ('master', 'icon'):
            source = (ROOT / f'{key}-{kind}.svg').read_text()
            tree = ET.fromstring(source)
            for style in list(tree.findall(NS + 'style')):
                if '@font-face' in (style.text or ''):
                    tree.remove(style)
            source = ET.tostring(tree, encoding='unicode')
            vector = outlined(source)
            for theme in ('light', 'dark', 'mono'):
                stem = key + ('-icon' if kind == 'icon' else '')
                artwork = recolor(vector, theme)
                (ROOT / f'{stem}-{theme}.svg').write_text(artwork)
            if kind == 'master':
                tree = ET.fromstring(source)
                faces = set()
                for node in tree.iter(NS + 'text'):
                    family = node.get('font-family').split(',')[0].strip()
                    faces.add((family, float(node.get('font-weight', 600)), float(node.get('data-opsz', 72))))
                css = []
                for family, weight, optical in faces:
                    buffer = io.BytesIO()
                    font(family, weight, optical).save(buffer)
                    encoded = base64.b64encode(buffer.getvalue()).decode()
                    css.append(f"@font-face{{font-family:'{family}';font-weight:{weight:g};src:url(data:font/ttf;base64,{encoded}) format('truetype')}}")
                for node in tree.iter():
                    node.tag = node.tag.removeprefix(NS)
                style = ET.Element('style')
                style.text = ''.join(css)
                tree.insert(0, style)
                tree.set('xmlns', 'http://www.w3.org/2000/svg')
                editable = ET.tostring(tree, encoding='unicode')
                (ROOT / f'{key}-editable.svg').write_text(editable)
                (ROOT / f'{key}-master.svg').write_text(editable)


def rect(x, y, width, height, color, radius=0, stroke=None):
    border = f' stroke="{stroke}" stroke-width="1"' if stroke else ''
    return f'<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="{radius}" fill="{color}"{border}/>'


def size_strip(key, theme, x, y, color):
    result = []
    for size, offset in ((64, 0), (32, 100), (16, 172)):
        result.append(place(ROOT / f'{key}-icon-{theme}.svg', x + offset, y + 64 - size, size, size))
        result.append(label(f'{size}px', x + offset, y + 84, 11, color, weight=500))
    return ''.join(result)


def comparison(notes):
    body = [rect(0, 0, 1800, 1800, '#EFEDEA'),
            label('RED LETTER / SHARED GROUND HYBRIDS', 64, 62, 15, tracking=1.5),
            label('Shared space. New signatures.', 64, 145, 76, family='Newsreader', weight=500),
            label('Opposing curves + the original circular and stacked identity · Five open directions', 67, 193, 16, weight=450)]
    columns = [(392, 'ONE COLOR', 'mono', '#FFFFFF', INK),
               (842, 'LIGHT / WARM PAPER', 'light', PAPER, INK),
               (1292, 'DARK / PRINTING INK', 'dark', INK, BLUSH)]
    for x, title, theme, background, foreground in columns:
        body.append(label(title, x + 20, 246, 12, INK, tracking=1.3))
    for index, note in enumerate(notes):
        y, key = 270 + index * 284, f'{index+1:02}'
        body += [label(key, 66, y + 35, 17, CRIMSON),
                 label(note['name'], 66, y + 86, 29, family='Newsreader', weight=600)]
        for line_index, line in enumerate(textwrap.wrap(note['territory'], width=28)):
            body.append(label(line, 67, y + 119 + 19 * line_index, 13, weight=500))
        for x, title, theme, background, foreground in columns:
            logo_width = 280 if key == '04' else 370
            body += [rect(x, y, 422, 264, background),
                     place(ROOT / f'{key}-{theme}.svg', x + (422 - logo_width) / 2, y + 20, logo_width, 132),
                     size_strip(key, theme, x + 97, y + 165, foreground)]
    body += [label('Each row uses identical geometry across themes. Compact marks are shown at their labelled pixel sizes.', 66, 1745, 14, weight=450),
             label('Concepts for discussion / no identity has been selected', 66, 1775, 12, CRIMSON, weight=650)]
    (ROOT / 'comparison.svg').write_text(svg(''.join(body), 1800, 1800, 'Five Red Letter hybrids: monochrome, light and dark'))


def phone(key, x, y, dark=False):
    background, foreground = (INK, BLUSH) if dark else (PAPER, INK)
    muted = '#BAAAAA' if dark else '#767173'
    border = '#4A4146' if dark else '#DDD5D4'
    theme = 'dark' if dark else 'light'
    extra = 36 if key == '05' else 0
    b = [rect(x, y, 352, 532 + extra, '#191719', 34), rect(x + 6, y + 6, 340, 520 + extra, background, 29),
         label('9:41', x + 26, y + 29, 11, foreground, weight=700),
         rect(x + 278, y + 19, 28, 9, foreground, 3),
         place(ROOT / f'{key}-{theme}.svg', x + 65, y + 52, 222, 50 + extra)]
    for offset in (0, 5, 10):
        b.append(rect(x + 24, y + 70 + offset + extra / 2, 16, 2, foreground))
    b.append(f'<g transform="translate(0 {extra})">')
    b += [label('India', x + 25, y + 130, 11, foreground), label('World', x + 83, y + 130, 11, foreground),
          label('Business', x + 151, y + 130, 11, foreground), label('Tech', x + 246, y + 130, 11, foreground),
          rect(x + 24, y + 144, 304, 1, border),
          label('EVENING EDITION', x + 25, y + 171, 9, muted, tracking=1.0),
          label('THE BIG PICTURE', x + 25, y + 208, 9, CRIMSON if not dark else CORAL, tracking=.8),
          label('A clearer view', x + 24, y + 257, 37, foreground, 'Newsreader', 550),
          label('of a changing', x + 24, y + 299, 37, foreground, 'Newsreader', 550),
          label('world.', x + 24, y + 341, 37, foreground, 'Newsreader', 550),
          label('Stories, perspectives, and useful context.', x + 25, y + 371, 12, foreground, weight=450),
          label('Illustrative article / 5 min read', x + 25, y + 399, 10, muted, weight=500),
          rect(x + 24, y + 418, 304, 2, foreground),
          label('LATEST BRIEFING', x + 25, y + 446, 9, muted, tracking=.9),
          label('The stories behind the headlines.', x + 24, y + 475, 19, foreground, 'Newsreader', 550),
          rect(x + 132, y + 510, 88, 4, foreground, 2), '</g>']
    return ''.join(b)


def article_card(key, x, y, dark=False):
    background, foreground = (INK, BLUSH) if dark else (PAPER, INK)
    muted = '#BAAAAA' if dark else '#767173'
    border = '#4A4146' if dark else '#DDD5D4'
    theme = 'dark' if dark else 'light'
    b = [rect(x, y, 736, 360, background, 0, border),
         place(ROOT / f'{key}-{theme}.svg', x + 32, y + 22 if key == '05' else y + 29, 245, 92 if key == '05' else 54),
         label('THE BIG PICTURE', x + 34, y + 135, 11, CORAL if dark else CRIMSON, tracking=1.2),
         label('A little more context.', x + 30, y + 201, 52, foreground, 'Newsreader', 550),
         label('A clearer perspective.', x + 30, y + 258, 52, foreground, 'Newsreader', 550),
         rect(x + 32, y + 290, 672, 1, border),
         label('Illustrative shared article', x + 34, y + 327, 12, muted, weight=500),
         label('5 min read', x + 618, y + 327, 12, muted, weight=500)]
    return ''.join(b)


def board(key, note):
    b = [rect(0, 0, 1300, 1430, '#EFEDEA'),
         label(f'{key} / {note["territory"].upper()}', 64, 56, 13, tracking=1.2),
         label(note['name'], 64, 128, 60, family='Newsreader', weight=550)]
    for index, line in enumerate(textwrap.wrap(note['premise'], width=100)):
        if index < 3:
            b.append(label(line, 66, 171 + index * 23, 15, weight=450))
    b += [rect(64, 251, 1172, 213, '#FFFFFF'), label('ONE COLOR / PRIMARY IDENTITY', 88, 282, 11, tracking=1.1),
          place(ROOT / f'{key}-mono.svg', 170, 304, 960, 146)]
    for theme, x, background, foreground in [('light', 64, PAPER, INK), ('dark', 662, INK, BLUSH)]:
        b += [rect(x, 486, 574, 202, background),
              label(f'{theme.upper()} THEME', x + 24, 520, 11, foreground, tracking=1.1),
              place(ROOT / f'{key}-{theme}.svg', x + 36, 541, 502, 126)]
    b += [label('MOBILE MASTHEAD / LIGHT', 66, 738, 11, tracking=1.0),
          label('SHARED ARTICLE / DARK', 500, 738, 11, tracking=1.0),
          phone(key, 64, 764), article_card(key, 500, 764, True),
          label('COMPACT MARK / ACTUAL PIXEL SIZES', 503, 1179, 11, tracking=1.0),
          size_strip(key, 'light', 505, 1204, INK),
          rect(838, 1164, 398, 167, INK),
          size_strip(key, 'dark', 872, 1189, BLUSH),
          label('Same shape. Different foreground.', 866, 1310, 11, BLUSH, weight=450),
          label('Newsreader + Manrope provide the website context. Logo weight and lettering remain exploratory.', 66, 1369, 13, weight=450),
          label('Shared Ground hybrids / geometry and lettering remain open', 66, 1398, 11, CRIMSON, weight=650)]
    (ROOT / f'{key}-board.svg').write_text(svg(''.join(b), 1300, 1430, f'Red Letter concept {key}: {note["name"]}'))


def html(notes):
    navigation, cards = [], []
    for index, note in enumerate(notes):
        key = f'{index+1:02}'
        navigation.append(f'<a href="#concept-{key}">{key} {escape(note["name"])}</a>')
        strengths = ''.join(f'<li>{escape(item)}</li>' for item in note['strengths'])
        risks = ''.join(f'<li>{escape(item)}</li>' for item in note['risks'])
        downloads = ' · '.join(f'<a href="{key}-{theme}.svg" download>{theme.capitalize()} SVG</a>' for theme in ['mono', 'light', 'dark'])
        downloads += f' · <a href="{key}-editable.svg" download>Editable lettering SVG</a>'
        icons = ' · '.join(f'<a href="{key}-icon-{theme}.svg" download>{theme.capitalize()} icon</a>' for theme in ['mono', 'light', 'dark'])
        strips = ''.join('<div class="sizes ' + theme + '">' + ''.join(
            f'<div><img src="{key}-icon-{theme}.svg" width="{size}" height="{size}" alt="{escape(note["name"])} compact mark at {size} pixels"><span>{size}px</span></div>'
            for size in (64, 32, 16)) + '</div>' for theme in ('light', 'dark', 'mono'))
        cards.append(f'''<details class="concept" id="concept-{key}"><summary><span>{key}</span><strong>{escape(note['name'])}</strong><small>{escape(note['territory'])}</small></summary>
<div class="detail"><div><a href="{key}-board.png" target="_blank" rel="noopener"><img class="board" src="{key}-board.png" alt="{escape(note['name'])}: one color, light, dark, mobile and shared article examples" loading="lazy"></a></div><aside><p class="eyebrow">Design premise</p><h3>{escape(note['name'])}</h3><p>{escape(note['premise'])}</p><h4>From Shared Ground</h4><p>{escape(note['from_shared_ground'])}</p><h4>From the original branding</h4><p>{escape(note['from_original'])}</p><h4>Distinctive detail</h4><p>{escape(note['detail'])}</p><h4>Typography</h4><p>{escape(note['typography'])}</p><h4>Compact marks / actual browser sizes</h4>{strips}<h4>Strengths</h4><ul>{strengths}</ul><h4>Further consideration</h4><ul>{risks}</ul><h4>Vector artwork</h4><p class="downloads">{downloads}</p><p class="downloads">{icons}</p><p class="downloads"><a href="{key}-board.svg" download>Presentation SVG</a> · <a href="{key}-board.png" download>Presentation PNG</a></p></aside></div></details>''')
    document = '''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Red Letter / Shared Ground hybrids</title><style>
@font-face{font-family:Newsreader;src:url(../../../fonts/Newsreader.ttf);font-weight:200 800;font-display:swap}@font-face{font-family:Manrope;src:url(../../../fonts/Manrope.ttf);font-weight:200 800;font-display:swap}
*{box-sizing:border-box}html{scroll-behavior:smooth}body{margin:0;background:#FAF9F6;color:#242325;font:15px/1.65 Manrope,sans-serif}main{max-width:1520px;margin:auto;padding:48px 32px}.eyebrow{font-size:11px;font-weight:700;letter-spacing:.16em;text-transform:uppercase;color:#A32846}header{padding-bottom:28px;border-bottom:1px solid #DCD6D5}h1,h2,h3{font-family:Newsreader,serif;font-weight:550;line-height:1.05}h1{font-size:clamp(42px,6vw,82px);margin:18px 0}h2{font-size:36px;margin:0 0 18px}h3{font-size:36px;margin:12px 0 22px}h4{font-size:12px;letter-spacing:.04em;margin:26px 0 8px}header>p{max-width:72ch}a{color:inherit;text-underline-offset:4px}a:hover{color:#A32846}a:focus-visible,summary:focus-visible{outline:3px solid #FF3962;outline-offset:5px}.intro{display:flex;justify-content:space-between;gap:20px;align-items:end}.intro>a{flex-shrink:0;font-size:12px}nav{display:flex;flex-wrap:wrap;gap:12px 26px;padding:24px 0;font-size:12px}nav a{text-decoration:none}.comparison{width:100%;height:auto;display:block;border:1px solid #E0DCDA}.caption{font-size:12px;color:#797073}.reference{margin:0 0 26px;border:1px solid #DCD6D5;padding:0 20px 20px}.reference summary{font-size:14px}.reference-mark{width:100%;max-height:160px;object-fit:contain;margin:20px 0 30px}.concept{border-top:1px solid #DCD6D5;margin-top:18px;scroll-margin-top:20px}.concept:last-of-type{border-bottom:1px solid #DCD6D5}summary{cursor:pointer;display:flex;align-items:center;gap:22px;padding:22px 0;list-style:none}summary::-webkit-details-marker{display:none}summary>span{font-size:12px;color:#A32846}summary strong{font:550 34px/1.1 Newsreader,serif}summary small{margin-left:auto;font-size:12px;color:#797073}summary::after{content:'+';font-size:25px;font-weight:300;margin-left:12px}details[open]>summary::after{content:'−'}.detail{display:grid;grid-template-columns:minmax(0,2fr) minmax(270px,1fr);gap:36px;padding-bottom:40px}.board{display:block;width:100%;height:auto}aside{padding:10px 0}aside p{font-size:13px}aside ul{padding-left:18px;font-size:13px}aside li{margin:8px 0}.downloads{font-size:12px!important;line-height:2.1}.sizes{display:flex;gap:28px;align-items:end;padding:16px 20px;margin:8px 0;background:#FAF9F6}.sizes.dark{background:#242325;color:#FFDDDD}.sizes.mono{background:white}.sizes div{display:flex;flex-direction:column;align-items:center;gap:6px}.sizes img{display:block;max-width:none}.sizes span{font-size:10px}.criteria{margin:44px 0;overflow-x:auto}table{border-collapse:collapse;width:100%;font-size:13px}th,td{padding:16px 20px 16px 0;border-bottom:1px solid #DCD6D5;text-align:left;vertical-align:top}th{font-size:11px;text-transform:uppercase;letter-spacing:.08em}footer{border-top:1px solid #DCD6D5;padding-top:24px;font-size:12px;color:#797073}@media(max-width:800px){main{padding:28px 18px}.intro{display:block}.intro>a{display:inline-block;margin-top:12px}.detail{grid-template-columns:1fr;gap:14px}summary{gap:12px;flex-wrap:wrap}summary small{width:100%;order:3;margin-left:28px}summary strong{font-size:29px}summary::after{margin-left:auto}aside{padding:0 8px}nav{gap:10px 18px}}
</style></head><body><main><header><p class="eyebrow">Red Letter / Shared Ground hybrids</p><div class="intro"><div><h1>Shared space. New signatures.</h1><p>Five new identities combine Shared Ground’s opposing curves and open center with the original logos’ overlapping circles, coral placement, and stacked lettering. The supplied Newsreader and Manrope files support the exploration; logo lettering remains open.</p></div><a href="red-letter-shared-ground-hybrids.zip" download>Download the exploration package ↗</a></div></header><nav aria-label="Explore the five logo concepts">''' + ''.join(navigation) + '''</nav><details class="reference"><summary>The two reference families</summary><h4>Shared Ground</h4><img class="reference-mark" src="reference-shared-ground.svg" alt="Shared Ground, the previous opposing-curve logo"><h4>Original branding: all six assets</h4><img class="comparison" src="references.png" alt="All six original logos, showing the circle relationship and stacked lowercase lettering"><p class="caption">Shared Ground supplies the opposing curved bodies and central opening. Each concept below explains its connection to both reference families.</p></details><section aria-label="Neutral comparison sheet"><a href="comparison.png" target="_blank" rel="noopener"><img class="comparison" src="comparison.png" alt="Five logo concepts compared in monochrome, light and dark themes"></a><p class="caption">Select a direction below to see its typography, compact mark, mobile masthead, shared article card, and design notes. All concepts remain open for discussion.</p></section>''' + ''.join(cards) + '''<section class="criteria"><p class="eyebrow">How to compare</p><h2>Recognition, relevance, and real use.</h2><table><thead><tr><th>Criterion</th><th>What to consider</th></tr></thead><tbody><tr><td>Recognition</td><td>Which visual feature can you remember after looking away?</td></tr><tr><td>Readability</td><td>Is the full name clear, particularly in the mobile masthead?</td></tr><tr><td>Relevance</td><td>Does the idea connect with reading, useful context, or an editorial voice?</td></tr><tr><td>Distinctiveness</td><td>Does its construction give it a recognizable signature within its category?</td></tr><tr><td>Editorial fit</td><td>Does it sit naturally beside Newsreader, Manrope, and the established palette?</td></tr><tr><td>Scalability</td><td>What survives in the labelled 64px, 32px, and 16px compact examples?</td></tr><tr><td>Consistency</td><td>Does the same shape carry the identity in mono, light, dark, and contextual uses?</td></tr></tbody></table></section><footer>Exploratory artwork. No logo, lettering treatment, or weight has been approved. Production website files have not been changed. Delivered logo SVGs use outlined glyphs; editable sources embed the actual font instances. Font licenses are included in the download package.</footer></main><script>
document.querySelectorAll('nav a').forEach(link=>link.addEventListener('click',()=>{document.querySelector(link.getAttribute('href')).open=true}));
</script></body></html>'''
    (ROOT / 'preview.html').write_text(document)


if __name__ == '__main__':
    prepare()
    subprocess.run(['node', str(ROOT / 'render.mjs'), '--bounds'], check=True)
    notes = [json.loads((ROOT / f'{number:02}-notes.json').read_text()) for number in range(1, 6)]
    comparison(notes)
    for number, note in enumerate(notes, 1):
        board(f'{number:02}', note)
    html(notes)
    subprocess.run(['node', str(ROOT / 'render.mjs')], check=True)
    print('Built five Shared Ground hybrids, six presentation PNGs, and the browsable comparison.')
