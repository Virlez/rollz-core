"""Run the browser entry point with real Chromium, routed static files and mocked RNG failure."""
from pathlib import Path
import mimetypes
import os
from playwright.sync_api import sync_playwright
root = Path(__file__).resolve().parents[1]
with sync_playwright() as p:
    browser = p.chromium.launch(executable_path=os.environ.get('CHROMIUM_PATH') or None, args=['--no-sandbox'])
    page = browser.new_page()
    page.on('pageerror', lambda error: print('Page error:', error, flush=True))
    page.on('console', lambda message: print('Console:', message.text, flush=True))
    def respond(route):
        from urllib.parse import urlsplit
        name = urlsplit(route.request.url).path.lstrip('/')
        target = (root / name).resolve()
        if not target.is_relative_to(root) or not target.is_file():
            route.fulfill(status=404, body='Not found')
            return
        content_type = 'application/wasm' if target.suffix == '.wasm' else 'text/javascript' if target.suffix in ('.js','.mjs') else mimetypes.guess_type(target)[0] or 'application/octet-stream'
        route.fulfill(status=200, body=target.read_bytes(), content_type=content_type)
    page.route('http://localhost/**', respond)
    page.goto('http://localhost/tests/browser.html' + ('?matrix' if os.environ.get('ROLLZ_MATRIX') else ''))
    page.wait_for_function("document.querySelector('#status').textContent !== 'running'", timeout=30000)
    state=page.locator('#status').inner_text()
    print(state)
    assert state.startswith('PASS '), state
    browser.close()
