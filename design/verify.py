"""Verify relocation preservation, approved export provenance and local review links."""
from hashlib import sha256
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit
import json
import re

DESIGN = Path(__file__).resolve().parent
ROOT = DESIGN.parent


def digest(file):
    assert file.is_file(), f'Missing file: {file}'
    return sha256(file.read_bytes()).hexdigest()


def local_link(page, value):
    url = urlsplit(value)
    if url.scheme or not url.path:
        return
    target = page.parent / unquote(url.path)
    assert target.exists(), f'Broken local link in {page.relative_to(ROOT)}: {value}'


class Links(HTMLParser):
    def __init__(self, page):
        super().__init__()
        self.page = page

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if key in ('href', 'src', 'data-light', 'data-dark') and value:
                local_link(self.page, value)


def main():
    migration = json.loads((DESIGN / 'migration.json').read_text())['relocated_files']
    for old, record in migration.items():
        file = ROOT / record['path']
        assert digest(file) == record['sha256'], f'Archived file changed: {old}'
        if file.suffix in ('.svg', '.png', '.ttf', '.zip', '.jpg'):
            assert record['before_sha256'] == record['sha256'], f'Artwork changed during relocation: {old}'
    approved = DESIGN / 'brand/logo/approved/soft-pause'
    assets = json.loads((approved / 'manifest.json').read_text())['assets']
    for filename, record in assets.items():
        assert digest(ROOT / filename) == digest(ROOT / record['source']) == record['sha256'], filename
    html = list(DESIGN.rglob('*.html'))
    for page in html:
        text = page.read_text()
        Links(page).feed(text)
        for value in re.findall(r'url\(([^)]+)\)', text):
            local_link(page, value.strip('"\''))
    # Check navigation documents added for the new organization.
    docs = [DESIGN / 'README.md', DESIGN / 'brand/README.md',
            DESIGN / 'brand/PALETTE.md', DESIGN / 'brand/TYPOGRAPHY.md',
            DESIGN / 'brand/fonts/README.md', DESIGN / 'brand/logo/README.md',
            DESIGN / 'brand/logo/HISTORY.md', approved / 'README.md']
    for page in docs:
        for value in re.findall(r'\]\(([^)]+)\)', page.read_text()):
            local_link(page, value)
    print(f'Verified {len(migration)} relocated files, {len(assets)} approved exports, {len(html)} presentations and folder-guide links.')


if __name__ == '__main__':
    main()
