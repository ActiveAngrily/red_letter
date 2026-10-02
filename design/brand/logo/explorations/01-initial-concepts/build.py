"""Build self-contained logo wordmarks and a comparison sheet from the three icons."""
from pathlib import Path
from xml.etree import ElementTree as ET
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

ROOT = Path(__file__).resolve().parent
NS = '{http://www.w3.org/2000/svg}'
INK, BLUSH, PAPER = '#242325', '#FFDDDD', '#FAF9F6'

def font(name, weight):
    face = TTFont(ROOT.parents[2] / 'fonts' / f'{name}.ttf')
    axes = {'wght': weight}
    if name == 'Newsreader':
        axes['opsz'] = 72
    return instantiateVariableFont(face, axes, inplace=True)

def lettering(text, face, x, y, width, color):
    glyphs, cmap = face.getGlyphSet(), face.getBestCmap()
    pen, cursor = SVGPathPen(glyphs), 0
    for char in text:
        name = cmap[ord(char)]
        glyphs[name].draw(TransformPen(pen, (1, 0, 0, 1, cursor, 0)))
        cursor += face['hmtx'][name][0]
    scale = width / cursor
    return f'<path fill="{color}" transform="translate({x} {y}) scale({scale:.6f} {-scale:.6f})" d="{pen.getCommands()}"/>'

def icon(number, dark=False):
    suffix = '-dark' if dark else ''
    svg = ET.parse(ROOT / 'concepts' / f'concept-{number}{suffix}.svg').getroot()
    group = svg.find(NS + 'g')
    for element in group.iter():
        element.tag = element.tag.removeprefix(NS)
    return ET.tostring(group, encoding='unicode')

faces = [font('Newsreader', 600), font('Manrope', 800), font('Newsreader', 700)]
titles = ['RL Stamp', 'Folded Edition', 'Quotation Seal']
families = ['Newsreader 600', 'Manrope 800', 'Newsreader 700']
descriptions = [
    'An interlocked R and coral L. Compact, direct, and distinctly editorial.',
    'A bold open page with a coral folded corner. Clear and contemporary.',
    'Your overlapping circles become a quotation seal. A link to reporting and source voices.',
]
combinations = {}
for number, face in enumerate(faces, 1):
    for dark in (False, True):
        color = BLUSH if dark else INK
        drawing = '<g transform="translate(28 135) scale(.47)">' + icon(number, dark) + '</g>'
        drawing += '<g id="wordmark">' + lettering('Red Letter' if number != 2 else 'red letter', face, 305, 294, 650, color) + '</g>'
        svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 512" role="img" aria-labelledby="title"><title id="title">Red Letter — ' + titles[number-1] + '</title>' + drawing + '</svg>'
        path = ROOT / 'concepts' / f'concept-{number}-lockup{"-dark" if dark else ""}.svg'
        path.write_text(svg)
        combinations[number, dark] = drawing

# A raster comparison uses the same outlined glyphs as the editable SVG assets.
sheet = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1800 1130">', '<rect width="1800" height="1130" fill="'+PAPER+'"/>', '<rect y="610" width="1800" height="520" fill="'+INK+'"/>']
sheet += [lettering('Red Letter / logo directions', faces[0], 60, 80, 900, INK), lettering('LIGHT THEME', faces[1], 60, 148, 170, INK), lettering('DARK THEME', faces[1], 60, 668, 170, BLUSH)]
for dark in (False, True):
    y = 210 if not dark else 730
    color = BLUSH if dark else INK
    for number in (1, 2, 3):
        x = 60 + (number-1)*580
        sheet += [lettering(f'{number:02}  {titles[number-1]}', faces[1], x, y, 285, color), '<g transform="translate('+str(x-22)+' '+str(y+4)+') scale(.55)">'+combinations[number, dark]+'</g>']
        # Show the actual icon at 64, 32, and 16 pixels beside the lockup.
        for size, offset in [(64, 0), (32, 98), (16, 164)]:
            sheet.append(f'<g transform="translate({x+offset} {y+313-size}) scale({size/512})">{icon(number, dark)}</g>')
        sheet.append(lettering(families[number-1], faces[1], x, y+365, 180, color))
sheet.append('</svg>')
(ROOT / 'comparison.svg').write_text(''.join(sheet))

cards = []
for n in (1, 2, 3):
    sizes = ''.join(f'<figure><img class="themed" src="concepts/concept-{n}.svg" data-light="concepts/concept-{n}.svg" data-dark="concepts/concept-{n}-dark.svg" width="{s}" height="{s}" alt="{titles[n-1]} icon at {s} pixels"><figcaption>{s}px</figcaption></figure>' for s in (64, 32, 16))
    cards.append(f'''<article class="card"><p class="eyebrow">0{n} / {families[n-1]}</p><div class="logo"><img class="themed" src="concepts/concept-{n}-lockup.svg" data-light="concepts/concept-{n}-lockup.svg" data-dark="concepts/concept-{n}-lockup-dark.svg" alt="Red Letter {titles[n-1]} combination mark"></div><h2>{titles[n-1]}</h2><p>{descriptions[n-1]}</p><div class="sizes">{sizes}</div><p class="downloads"><a class="download" href="concepts/concept-{n}-lockup.svg" data-light="concepts/concept-{n}-lockup.svg" data-dark="concepts/concept-{n}-lockup-dark.svg" download>Combination SVG</a><a class="download" href="concepts/concept-{n}.svg" data-light="concepts/concept-{n}.svg" data-dark="concepts/concept-{n}-dark.svg" download>Icon SVG</a></p></article>''')
html = '''<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Red Letter — Logo concepts</title><style>
@font-face{font-family:Newsreader;src:url(../../../fonts/Newsreader.ttf);font-weight:200 800;font-display:swap}@font-face{font-family:Manrope;src:url(../../../fonts/Manrope.ttf);font-weight:200 800;font-display:swap}
*{box-sizing:border-box}body{--bg:#FAF9F6;--fg:#242325;--line:#24232533;margin:0;background:var(--bg);color:var(--fg);font:16px/1.55 Manrope,Arial,sans-serif}body.dark{--bg:#242325;--fg:#FFDDDD;--line:#FFDDDD33}main{max-width:1440px;margin:auto;padding:44px 28px}header{display:flex;justify-content:space-between;gap:24px;align-items:center;border-bottom:1px solid var(--line);padding-bottom:26px}.eyebrow{text-transform:uppercase;letter-spacing:.13em;font-size:11px;font-weight:700}h1,h2,h3{font-family:Newsreader,Georgia,serif;font-weight:600;line-height:1.1}h1{font-size:clamp(36px,5vw,64px);margin:12px 0}h2{font-size:32px;margin:0 0 14px}button,a{color:inherit}button{font:inherit;background:transparent;border:1px solid var(--line);padding:10px 16px;cursor:pointer;white-space:nowrap}button:focus-visible,a:focus-visible{outline:3px solid #FF3962;outline-offset:4px}.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,330px),1fr));gap:28px;margin-top:36px}.card{border:1px solid var(--line);padding:24px}.logo{height:210px;display:flex;align-items:center}.logo img{width:100%;height:auto}.card>p{max-width:36ch;font-size:14px;min-height:44px}.card .eyebrow{min-height:0}.sizes{display:flex;gap:26px;align-items:flex-end;margin:30px 0}figure{margin:0}figure img{display:block}figcaption{font-size:11px;margin-top:8px;opacity:.7}.downloads{display:flex;gap:20px;font-size:12px!important}.fonts{border-top:1px solid var(--line);margin-top:44px;padding-top:24px}.font-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,300px),1fr));gap:32px}.specimen{font:400 24px/1.5 Newsreader,Georgia,serif;max-width:42ch}.font-grid h3{font-size:36px;margin:12px 0}.sans h3{font-family:Manrope,Arial,sans-serif;font-weight:700}.pill{display:inline-block;background:#FF3962;color:#242325;padding:4px 10px;font-size:11px;font-weight:800}.note{font-size:13px;max-width:80ch}footer{margin-top:30px;font-size:12px;opacity:.75}@media(max-width:600px){header{align-items:flex-start;flex-direction:column}main{padding:24px 18px}.logo{height:180px}}
</style><body><main><header><div><p class="eyebrow">RED LETTER / IDENTITY EXPLORATION</p><h1>Logo concepts</h1><p>Warm editorial character. Coral, charcoal, and blush.</p></div><button id="theme" type="button" aria-pressed="false">Show dark theme</button></header><section class="grid" aria-label="Three logo concepts">''' + ''.join(cards) + '''</section><section class="fonts"><p class="eyebrow">RECOMMENDED TYPE PAIRING</p><div class="font-grid"><div><h3>Newsreader</h3><p class="specimen">A clearer view of the world.<br>Headlines with character. Articles made for reading.</p><p class="note">Use 600–700 for the masthead and headlines, 400 for article text.</p></div><div class="sans"><h3>Manrope</h3><p>Latest stories · World · Business · Technology</p><p class="note">Use 500–700 for navigation, bylines, metadata, and controls.</p><p><span class="pill">Newsreader + Inter also works</span></p></div></div></section><footer>SVG wordmarks are outlined from the real font files. The controls compare light and dark variants and icon sizes.</footer></main><script>
document.getElementById('theme').addEventListener('click',function(){const dark=document.body.classList.toggle('dark');this.textContent=dark?'Show light theme':'Show dark theme';this.setAttribute('aria-pressed',String(dark));document.querySelectorAll('.themed').forEach(img=>img.src=img.dataset[dark?'dark':'light']);document.querySelectorAll('.download').forEach(link=>link.href=link.dataset[dark?'dark':'light'])});
</script></body></html>'''
(ROOT / 'preview.html').write_text(html)
print('Built 6 combination SVGs, comparison.svg, and preview.html with authentic outlined typography.')
