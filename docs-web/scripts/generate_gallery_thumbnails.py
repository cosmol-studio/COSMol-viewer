"""Render the deployed Gallery in Chromium and package small WebP previews."""
import argparse
from base64 import b64decode, b64encode
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
from threading import Thread

from playwright.sync_api import expect, sync_playwright

from check_search_browser import StaticPagesHandler


def generate(public: Path, channel=None):
    output = public / "gallery-thumbs"
    output.mkdir(exist_ok=True)
    examples = Path(__file__).resolve().parents[2] / "cosmol_viewer/examples"
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(StaticPagesHandler, directory=public))
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch(channel=channel, args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
            page = browser.new_page(viewport={"width": 1140, "height": 860})
            errors = []
            page.on("pageerror", lambda exc: errors.append(str(exc)))
            # Check actual render dimensions before capturing, not just button state.
            page.add_init_script("""{
                const gl = WebGL2RenderingContext.prototype;
                const viewport = gl.viewport;
                gl.viewport = function(x, y, w, h) {
                    if (this.canvas.id === 'collection-canvas' && w === 1440 && h === 960)
                        window.hdPainted = true;
                    return viewport.call(this, x, y, w, h);
                };
            }""")
            # Previews do not exist on the first pass. The canvas is the only input.
            page.route("**/gallery-thumbs/*.webp", lambda route: route.fulfill(status=204))
            page.goto(f"http://127.0.0.1:{server.server_port}/gallery?example=flat_binding_site")
            page.add_style_tag(content="""
                .collection-view { width: 720px!important; height: 480px!important; border-radius:0!important }
            """)
            canvas = page.locator("#collection-canvas")
            expect(canvas).to_have_attribute("data-example", "flat_binding_site", timeout=120000)
            page.evaluate("window.originalCanvas = document.querySelector('#collection-canvas')")
            hd = page.locator("#collection-hd")
            expect(hd).to_have_attribute("aria-pressed", "false")
            hd.click()
            page.wait_for_function("window.hdPainted === true")
            page.add_style_tag(content=".collection-controls { visibility: hidden }")
            buttons = page.locator(".collection-rail button")
            ids = buttons.evaluate_all("items => items.map(item => item.dataset.id)")
            assert len(ids) >= 3 and len(set(ids)) == len(ids)
            previews = set()
            for index, key in enumerate(ids):
                buttons.nth(index).click()
                expect(canvas).to_have_attribute("data-example", key, timeout=90000)
                expect(hd).to_have_attribute("aria-pressed", "true")
                assert canvas.evaluate("c => c === window.originalCanvas && document.querySelectorAll('canvas').length === 1")
                for ext in ("py", "rs"):
                    filename = f"{key}.{ext}"
                    assert (examples / filename).is_file(), filename
                    expect(page.locator(f'.collection-sources a[href$="/{filename}"]')).to_have_count(1)
                # Capture the composited frame (WebGL need not preserve its drawing buffer).
                png = b64encode(canvas.screenshot()).decode("ascii")
                encoded = page.evaluate("""async png => {
                    const image = new Image();
                    image.src = 'data:image/png;base64,' + png;
                    await image.decode();
                    const out = document.createElement('canvas');
                    out.width = 240; out.height = 160;
                    const ctx = out.getContext('2d');
                    ctx.imageSmoothingQuality = 'high';
                    ctx.drawImage(image, 0, 0, out.width, out.height);
                    const pixels = ctx.getImageData(0, 0, out.width, out.height).data;
                    if (new Set(new Uint32Array(pixels.buffer)).size < 8) throw Error('Blank frame');
                    return out.toDataURL('image/webp', 0.84).split(',')[1];
                }""", png)
                data = b64decode(encoded)
                assert data[8:12] == b"WEBP" and data not in previews, key
                previews.add(data)
                (output / f"{key}.webp").write_bytes(data)
                print(key, len(data), flush=True)
            # Verify keyboard wraparound, mobile layout and the packaged images.
            page.unroute("**/gallery-thumbs/*.webp")
            page.locator(".collection-rail button").last.press("ArrowRight")
            expect(canvas).to_have_attribute("data-example", ids[0], timeout=60000)
            page.set_viewport_size({"width": 390, "height": 844})
            page.goto(f"http://127.0.0.1:{server.server_port}/gallery?example={ids[2]}")
            expect(canvas).to_have_attribute("data-example", ids[2], timeout=90000)
            expect(hd).to_have_attribute("aria-pressed", "false")
            expect(page.locator("#collection-play")).to_have_attribute("aria-label", "Play slideshow")
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
            assert page.locator(".collection-rail img").evaluate_all(
                "async imgs => {await Promise.all(imgs.map(i=>i.decode()));"
                "return imgs.every(i=>i.naturalWidth===240 && i.naturalHeight===160)}"
            )
            assert canvas.evaluate("""c => c.getBoundingClientRect().bottom <=
                document.querySelector('.collection-controls').getBoundingClientRect().top + 1""")
            assert not errors, errors
            browser.close()
    finally:
        server.shutdown()
        server.server_close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("public", type=Path)
    parser.add_argument("--channel", default=None)
    args = parser.parse_args()
    generate(args.public.resolve(), args.channel)
