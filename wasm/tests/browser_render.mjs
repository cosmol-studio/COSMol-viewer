// Real WebGL smoke test, separate from mocked Notebook/Node decoder checks.
import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { createServer } from "node:http";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import test from "node:test";

const root = fileURLToPath(new URL("../../", import.meta.url));
const pkg = process.env.COSMOL_VIEWER_WASM_PKG || join(root, "wasm/pkg");
const playwright = process.env.PLAYWRIGHT_MODULE || join(root, "target/browser-check/node_modules/playwright/index.mjs");
const { chromium } = await import(pathToFileURL(playwright));

async function checkSilhouetteWidth(page) {
    const view = await page.evaluateHandle(async () => {
        const cv = await import("@cosmol-studio/cosmol-viewer");
        const canvas = document.createElement("canvas");
        canvas.id = "silhouette-width-test";
        canvas.style.cssText = "display:block;width:320px;height:240px";
        document.body.append(canvas);
        const scene = cv.Scene.new();
        const black = new Uint8Array([0, 0, 0]);
        const ink = new Uint8Array([255, 0, 255]);
        const white = new Uint8Array([255, 255, 255]);
        scene.setBackgroundColor(black);
        scene.setLighting(1, 0, 0, 1, white);
        const sphere = cv.Sphere.new(new Float32Array([0, 0, 0]), 1);
        const whiteSphere = sphere.color(white);
        const localSphere = whiteSphere.silhouettes(ink, 3);
        const viewer = cv.Viewer.new(canvas.id);
        const captureRow = async () => {
            const png = await viewer.takeScreenshot();
            const bitmap = await createImageBitmap(new Blob([png], { type: "image/png" }));
            const { width, height } = bitmap;
            const ctx = new OffscreenCanvas(width, height).getContext("2d");
            ctx.drawImage(bitmap, 0, 0);
            bitmap.close();
            return ctx.getImageData(Math.floor(width / 2), Math.floor(height / 2), Math.ceil(width / 2), 1).data;
        };
        return {
            async measure({ scoped, deltaY = 0 }) {
                scene.set("sphere", scoped ? localSphere : whiteSphere);
                scene.setSilhouettes(!scoped, ink, 3, 1);
                await viewer.render(scene);
                if (deltaY !== 0) {
                    await viewer.takeScreenshot();
                    canvas.dispatchEvent(new WheelEvent("wheel", { deltaY }));
                    // Let egui finish applying the smoothed scroll event.
                    await new Promise(resolve => setTimeout(resolve, 450));
                }
                const outlined = await captureRow();
                // Keep the same depth framebuffer and hide the edge against the background.
                scene.set("sphere", whiteSphere);
                scene.setSilhouettes(true, black, 3, 1);
                viewer.update(scene);
                const bare = await captureRow();
                let width = 0;
                let radius = 0;
                for (let i = 0; i < outlined.length; i += 4) {
                    if (bare[i] > 0) radius++;
                    else width += Math.max(0, outlined[i] - outlined[i + 1]) / 255;
                }
                return { width, radius, cssHeight: canvas.clientHeight, pixelHeight: canvas.height };
            },
            close() {
                viewer.close();
                for (const handle of [viewer, scene, localSphere, whiteSphere, sphere]) handle.free();
            },
        };
    });
    try {
        const measure = (scoped, deltaY = 0) => view.evaluate((v, input) => v.measure(input), { scoped, deltaY });
        const checkWidth = ({ width }, expected) =>
            assert.ok(Math.abs(width - expected) < 0.25, `Expected a ${expected}px outline, measured ${width}px`);
        for (const scoped of [false, true]) {
            const initial = await measure(scoped);
            const smaller = await measure(scoped, -550);
            const larger = await measure(scoped, 550);
            assert.ok(smaller.radius < initial.radius && larger.radius > initial.radius, "Wheel did not zoom the structure");
            for (const result of [initial, smaller, larger]) checkWidth(result, 3);
        }

        const cdp = await page.context().newCDPSession(page);
        try {
            for (const deviceScaleFactor of [1.5, 2, 1]) {
                await cdp.send("Emulation.setDeviceMetricsOverride", {
                    ...page.viewportSize(), deviceScaleFactor, mobile: false,
                });
                const expectedHeight = 240 * deviceScaleFactor;
                await page.waitForFunction(
                    height => document.getElementById("silhouette-width-test").height === height,
                    expectedHeight, { timeout: 6000 },
                );
                for (const scoped of [false, true]) {
                    const result = await measure(scoped);
                    assert.equal(result.cssHeight, 240);
                    assert.equal(result.pixelHeight, expectedHeight);
                    checkWidth(result, 3 * deviceScaleFactor);
                }
            }
        } finally {
            await cdp.detach();
        }
    } finally {
        await view.evaluate(v => v.close());
        await view.dispose();
    }
}

test("typed JS scenes render/update/screenshot and animations play in a real browser", { timeout: 60000 }, async () => {
    const ckRoot = join(pkg, "node_modules/@cosmol-studio/cosmolkit");
    const files = new Map([
        ["index.js", join(pkg, "index.js")],
        ["protein.cif", join(root, "cosmol_viewer/examples/6fi1.cif")],
        ["cosmol_viewer_wasm.js", join(pkg, "cosmol_viewer_wasm.js")],
        ["cosmol_viewer_wasm_bg.wasm", join(pkg, "cosmol_viewer_wasm_bg.wasm")],
        ["ck/index.js", join(ckRoot, "index.js")],
        ["ck/cosmolkit_wasm.js", join(ckRoot, "cosmolkit_wasm.js")],
        ["ck/cosmolkit_wasm_bg.wasm", join(ckRoot, "cosmolkit_wasm_bg.wasm")],
    ]);
    for (const file of await readdir(join(ckRoot, "snippets"), { recursive: true, withFileTypes: true })) {
        if (file.isFile()) {
            const path = join(file.parentPath, file.name);
            const name = path.slice(ckRoot.length + 1).replaceAll("\\", "/");
            files.set(`ck/${name}`, path);
        }
    }
    const loads = new Map();
    const server = createServer(async (request, response) => {
        const name = request.url.slice(1);
        if (request.url === "/") {
            response.setHeader("Content-Type", "text/html");
            response.end('<!doctype html><html><head><script type="importmap">{"imports":{"@cosmol-studio/cosmol-viewer":"/index.js","@cosmol-studio/cosmolkit":"/ck/index.js"}}</script></head><body><section id="viewport"><canvas id="viewer" width="128" height="128"></canvas></section><canvas id="mounted" width="128" height="128"></canvas><canvas id="animation" width="128" height="128"></canvas></body></html>');
        } else if (files.has(name)) {
            try {
                response.setHeader("Content-Type", name.endsWith(".wasm") ? "application/wasm" : "text/javascript");
                loads.set(name, (loads.get(name) || 0) + 1);
                response.end(await readFile(files.get(name)));
            } catch (error) { response.writeHead(500).end(String(error)); }
        } else { response.writeHead(404).end(); }
    });
    await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
    let browser;
    try {
        browser = await chromium.launch({
            headless: true,
            executablePath: process.env.BROWSER_EXECUTABLE,
            args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
        });
        const page = await browser.newPage({ deviceScaleFactor: 1 });
        const errors = [];
        page.on("pageerror", error => errors.push(String(error)));
        page.on("dialog", dialog => { errors.push(dialog.message()); dialog.dismiss(); });
        await page.goto(`http://127.0.0.1:${server.address().port}/`);
        const result = await page.evaluate(async () => {
            const cv = await import("@cosmol-studio/cosmol-viewer");
            const ck = await import("@cosmol-studio/cosmolkit");
            // No init calls or manual constructor registration in the consumer.
            const importedAgain = cv === await import("@cosmol-studio/cosmol-viewer");
            const hasDefaultInit = "default" in cv;
            const molecule = ck.Molecule.fromSmiles("CO").withAdded3dConformer([[0, 0, 0], [2, 0, 0]]);
            const molecularScene = cv.Scene.new();
            const palette = cv.MoleculeColors.new({C: new Uint8Array([114, 132, 154])});
            molecularScene.setMoleculePalette(palette);
            molecularScene.add(molecule);
            const molecularShapes = molecularScene.shapeCount();
            molecularScene.free();
            palette.free();
            molecule.free();
            const scene = cv.Scene.new();
            scene.set("sphere", cv.Sphere.new(new Float32Array([0, 0, 0]), 1));
            scene.setBackgroundColor(new Uint8Array([0, 0, 0]));
            const viewer = cv.Viewer.new("viewer");
            let beforeRender;
            try { await viewer.takeScreenshot(); } catch (error) { beforeRender = String(error); }
            let invalidDispatch;
            try { viewer.dispatch("invalid-payload"); } catch (error) { invalidDispatch = String(error); }
            const starting = viewer.render(scene);
            // WebGL startup can finish synchronously. A second call either
            // queues a scene or rejects while initialization is still pending.
            const duplicateStart = await viewer.render(scene).then(() => "queued", error => String(error));
            await starting;
            const first = Array.from(await viewer.takeScreenshot());
            scene.setBackgroundColor(new Uint8Array([255, 255, 255]));
            viewer.update(scene);
            viewer.cameraParameterLogging(false);
            const second = Array.from(await viewer.takeScreenshot());
            viewer.showCameraParameters(true);
            const cameraOverlay = Array.from(await viewer.takeScreenshot());
            viewer.showFps(true);
            const combinedOverlay = Array.from(await viewer.takeScreenshot());
            // Enabling diagnostics must not turn a static scene into a render loop.
            const canvas = document.querySelector("canvas:not(#mounted)");
            const gl = canvas.getContext("webgl2");
            let draws = 0;
            const draw = gl.drawElements.bind(gl);
            gl.drawElements = (...args) => { draws++; return draw(...args); };
            await new Promise(resolve => setTimeout(resolve, 300));
            const settledDraws = draws;
            await new Promise(resolve => setTimeout(resolve, 300));
            const idleDraws = draws - settledDraws;
            // The single idle deadline must update the readout to zero, then stop.
            await new Promise(resolve => setTimeout(resolve, 1200));
            const zeroOverlay = Array.from(await viewer.takeScreenshot());
            await new Promise(resolve => setTimeout(resolve, 300));
            const afterZeroDraws = draws;
            await new Promise(resolve => setTimeout(resolve, 1200));
            const laterIdleDraws = draws - afterZeroDraws;
            const stillZeroOverlay = Array.from(await viewer.takeScreenshot());
            viewer.update(scene);
            const resumedOverlay = Array.from(await viewer.takeScreenshot());
            gl.drawElements = draw;
            viewer.showCameraParameters(false);
            viewer.showFps(false);
            const hiddenOverlay = Array.from(await viewer.takeScreenshot());
            const concurrent = await Promise.all([
                viewer.takeScreenshot(), viewer.takeScreenshot(), viewer.takeScreenshot(),
            ]);
            // Queue more commands than the App's per-frame budget; no browser
            // polling loop should be necessary to reach the final screenshot.
            for (let i = 0; i < 12; i++) viewer.cameraParameterLogging(false);
            await viewer.takeScreenshot();
            // Let the first async request enqueue before a later scene update.
            const beforeUpdate = viewer.takeScreenshot();
            await Promise.resolve();
            scene.setBackgroundColor(new Uint8Array([0, 0, 0]));
            viewer.update(scene);
            const afterUpdate = viewer.takeScreenshot();
            const barrier = await Promise.all([beforeUpdate, afterUpdate]);
            const mounted = cv.Viewer.new("mounted");
            await mounted.render(scene);
            mounted.update(scene);
            await mounted.takeScreenshot();
            const protein = ck.Protein.fromMmcif(await (await fetch("/protein.cif")).text());
            const selector = cv.select(protein);
            const atoms = selector.atoms();
            const residues = atoms.residueIds([10, 11, 12, 13, 14]);
            const sidechain = residues.sidechain();
            const rest = atoms.difference(sidechain);
            const proteinScene = cv.Scene.new();
            const balls = cv.Style.ballAndStick();
            const red = balls.color(new Uint8Array([255, 68, 68]));
            proteinScene.set("rest", rest, balls);
            proteinScene.set("highlight", sidechain, red);
            proteinScene.recenterOn(protein);
            proteinScene.setScale(0.2);
            await mounted.render(proteinScene);
            const proteinImage = Array.from(await mounted.takeScreenshot());
            proteinScene.removeShape("highlight");
            mounted.update(proteinScene);
            const withoutSidechain = Array.from(await mounted.takeScreenshot());
            const cartoon = cv.Style.cartoon();
            proteinScene.set("rest", protein, cartoon);
            proteinScene.setSilhouettes(true, new Uint8Array([220, 17, 155]));
            mounted.update(proteinScene);
            const outlinePng = await mounted.takeScreenshot();
            const countSilhouettes = async (png, [r, g, b]) => {
                const bitmap = await createImageBitmap(new Blob([png], { type: "image/png" }));
                const readback = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d");
                readback.drawImage(bitmap, 0, 0);
                const pixels = readback.getImageData(0, 0, bitmap.width, bitmap.height).data;
                let count = 0;
                for (let i = 0; i < pixels.length; i += 4) {
                    if (pixels[i] === r && pixels[i + 1] === g && pixels[i + 2] === b) count++;
                }
                bitmap.close();
                return count;
            };
            const silhouettePixels = await countSilhouettes(outlinePng, [220, 17, 155]);
            proteinScene.setMultishadow(true, 16);
            mounted.update(proteinScene);
            const shadowPng = await mounted.takeScreenshot();
            proteinScene.setMultishadow(false);
            mounted.update(proteinScene);
            const restoredPng = await mounted.takeScreenshot();
            const shadowChanged = !shadowPng.every((byte, i) => byte === outlinePng[i]);
            const shadowRestored = restoredPng.length === outlinePng.length
                && restoredPng.every((byte, i) => byte === outlinePng[i]);
            const localInk = new Uint8Array([29, 191, 87]);
            const localCartoon = cartoon.silhouettes(localInk, 2);
            proteinScene.set("rest", protein, localCartoon);
            proteinScene.setSilhouettes(false);
            proteinScene.setMultishadow(true, 8);
            mounted.update(proteinScene);
            const localSilhouettePixels = await countSilhouettes(await mounted.takeScreenshot(), localInk);
            const glError = document.getElementById("mounted").getContext("webgl2").getError();
            localCartoon.free();
            cartoon.free();
            for (const handle of [proteinScene, red, balls, rest, sidechain, residues, atoms, selector, protein]) handle.free();
            mounted.close();
            mounted.free();
            const preservedCanvas = !!document.getElementById("mounted");
            const animation = cv.Animation.new(0.05, -1n, false);
            animation.addFrame(scene);
            scene.setScale(1.5);
            animation.addFrame(scene);
            const playing = cv.Viewer.new("animation");
            const empty = cv.Animation.new(0.05, -1n, false);
            const emptyPlay = await playing.play(empty).then(() => "unexpected success", error => String(error));
            empty.free();
            await playing.play(animation);
            await playing.takeScreenshot();
            await playing.render(scene);
            const staticAfterPlay = Array.from(await playing.takeScreenshot());
            await playing.play(animation);
            await playing.takeScreenshot();
            await playing.render(scene);
            const staticAgain = Array.from(await playing.takeScreenshot());
            const shapes = scene.shapeCount();
            const frames = animation.frameCount();
            playing.close();
            const renderAfterClose = await playing.render(scene).then(() => "unexpected success", error => String(error));
            const playAfterClose = await playing.play(animation).then(() => "unexpected success", error => String(error));
            playing.free();
            const pending = viewer.takeScreenshot();
            await Promise.resolve();
            viewer.close();
            const closedWait = await pending.then(() => "unexpected success", error => String(error));
            let closedUpdate;
            try { viewer.update(scene); } catch (error) { closedUpdate = String(error); }
            viewer.free();
            animation.free();
            scene.free();
            return { proteinImage, withoutSidechain, silhouettePixels, localSilhouettePixels, glError, shadowChanged, shadowRestored, importedAgain, hasDefaultInit, molecularShapes, beforeRender, invalidDispatch, duplicateStart, emptyPlay, renderAfterClose, playAfterClose, staticAfterPlay, staticAgain, first, second, cameraOverlay, combinedOverlay, zeroOverlay,
                stillZeroOverlay, resumedOverlay, hiddenOverlay, idleDraws, laterIdleDraws, shapes, frames, preservedCanvas,
                concurrent: concurrent.map(png => Array.from(png.slice(0, 8))),
                barrier: barrier.map(png => Array.from(png)), closedWait, closedUpdate,
                viewerParent: document.getElementById("viewer")?.parentElement.id,
                remainingCanvases: document.querySelectorAll("canvas").length };
        });
        assert.deepEqual(errors, [], "Browser startup/renderer reported errors");
        assert.notDeepEqual(result.proteinImage, result.withoutSidechain, "Selected protein sidechains were not rendered");
        assert.ok(result.silhouettePixels > 32, "Cartoon depth outlines were not drawn");
        assert.ok(result.localSilhouettePixels > 32, "Local silhouettes were not drawn with the scene default off");
        assert.equal(result.glError, 0, "WebGL silhouette rendering reported an error");
        assert.equal(result.shadowChanged, true, "Multishadow did not shade the cartoon");
        assert.equal(result.shadowRestored, true, "Disabling Multishadow did not restore lighting");
        assert.equal(result.importedAgain, true);
        assert.equal(result.hasDefaultInit, false);
        assert.equal(result.molecularShapes, 1, "CK molecule must work immediately after importing Viewer");
        assert.equal(loads.get("cosmol_viewer_wasm_bg.wasm"), 1);
        assert.equal(loads.get("ck/cosmolkit_wasm_bg.wasm"), 1);
        assert.deepEqual(result.first.slice(0, 8), [137, 80, 78, 71, 13, 10, 26, 10]);
        assert.deepEqual(result.second.slice(0, 8), [137, 80, 78, 71, 13, 10, 26, 10]);
        assert.notDeepEqual(result.first, result.second, "Scene update did not change the screenshot");
        assert.notDeepEqual(result.second, result.cameraOverlay, "Camera overlay was not drawn");
        assert.notDeepEqual(result.cameraOverlay, result.combinedOverlay, "FPS overlay was not drawn");
        assert.deepEqual(result.hiddenOverlay, result.second, "Hiding overlays did not restore the scene");
        assert.equal(result.idleDraws, 0, "Diagnostics triggered continuous redraw of an idle scene");
        assert.notDeepEqual(result.zeroOverlay, result.combinedOverlay, "Idle FPS readout was not updated");
        assert.deepEqual(result.zeroOverlay, result.stillZeroOverlay, "Screenshots restarted idle FPS statistics");
        assert.equal(result.laterIdleDraws, 0, "Zero FPS repaint renewed the idle timer");
        assert.notDeepEqual(result.resumedOverlay, result.zeroOverlay, "Scene update did not resume FPS statistics");
        assert.deepEqual(result.concurrent, Array(3).fill([137, 80, 78, 71, 13, 10, 26, 10]));
        assert.deepEqual(result.barrier[0], result.second, "Later update changed an earlier screenshot");
        assert.notDeepEqual(result.barrier[0], result.barrier[1], "FIFO screenshot barrier did not preserve scene order");
        assert.match(result.closedWait, /closed/i);
        assert.match(result.closedUpdate, /closed/i);
        assert.equal(result.shapes, 1);
        assert.equal(result.frames, 2);
        assert.match(result.beforeRender, /before app initialization/);
        assert.match(result.invalidDispatch, /decode failed/);
        assert.match(result.duplicateStart, /^(queued|.*already in progress.*)$/);
        assert.match(result.emptyPlay, /at least one frame/);
        assert.match(result.renderAfterClose, /closed/i);
        assert.match(result.playAfterClose, /closed/i);
        assert.deepEqual(result.staticAfterPlay, result.staticAgain, "Switching playback back to a scene is not repeatable");
        assert.equal(result.preservedCanvas, true);
        assert.equal(result.viewerParent, "viewport", "Viewer moved or removed the page canvas");
        assert.equal(result.remainingCanvases, 3, "close must preserve caller-owned canvases");
        await checkSilhouetteWidth(page);
        assert.deepEqual(errors, [], "Browser reported errors during zoom or DPI changes");
    } finally {
        if (browser) await browser.close();
        server.closeAllConnections();
        await new Promise(resolve => server.close(resolve));
    }
});
