import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { createServer } from "node:http";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import test from "node:test";

const root = fileURLToPath(new URL("../../", import.meta.url));
const pkg = process.env.COSMOL_VIEWER_WASM_PKG || join(root, "wasm/pkg");
const { chromium } = await import(pathToFileURL(process.env.PLAYWRIGHT_MODULE || join(root, "target/browser-check/node_modules/playwright/index.mjs")));

test("viewer quality options preserve defaults, dimensions, line width, alpha and lifecycle", { timeout: 120000 }, async () => {
    const ckRoot = join(pkg, "node_modules/@cosmol-studio/cosmolkit");
    const files = new Map([
        ["index.js", join(pkg,"index.js")],
        ["cosmol_viewer_wasm.js", join(pkg,"cosmol_viewer_wasm.js")],
        ["cosmol_viewer_wasm_bg.wasm", join(pkg,"cosmol_viewer_wasm_bg.wasm")],
    ]);
    for (const entry of await readdir(ckRoot,{recursive:true,withFileTypes:true})) {
        if (entry.isFile()) {
            const path=join(entry.parentPath,entry.name);
            files.set(`ck/${path.slice(ckRoot.length+1).replaceAll("\\","/")}`,path);
        }
    }
    const server=createServer(async(req,res)=>{
        const name=new URL(req.url,"http://localhost").pathname.slice(1);
        if (!name) {
            res.setHeader("Content-Type","text/html");
            res.end('<!doctype html><script type="importmap">{"imports":{"@cosmol-studio/cosmol-viewer":"/index.js","@cosmol-studio/cosmolkit":"/ck/index.js"}}</script><canvas id="quality" style="width:193px;height:127px"></canvas>');
        } else if(files.has(name)) {
            res.setHeader("Content-Type",name.endsWith(".wasm")?"application/wasm":"text/javascript");
            res.end(await readFile(files.get(name)));
        } else res.writeHead(404).end();
    });
    await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
    let browser;
    try {
        browser=await chromium.launch({headless:true,args:process.env.COSMOL_VIEWER_HARDWARE_GL==="1"
            ? ["--enable-gpu",...(process.platform==="win32"?["--use-angle=d3d11"]:[])]
            : ["--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
        for (const dpr of [1,2]) {
            const page=await browser.newPage({deviceScaleFactor:1});
            const errors=[];
            page.on("pageerror",error=>errors.push(String(error)));
            page.on("dialog",dialog=>{errors.push(dialog.message());dialog.dismiss();});
            await page.goto(`http://127.0.0.1:${server.address().port}/`);
            const rendering=page.evaluate(async({dpr})=>{
                const cv=await import("@cosmol-studio/cosmol-viewer");
                const viewports=[];
                const viewport=WebGL2RenderingContext.prototype.viewport;
                WebGL2RenderingContext.prototype.viewport=function(x,y,w,h){viewports.push([w,h]);return viewport.call(this,x,y,w,h);};
                const check=(ok,message)=>{if(!ok)throw new Error(message);};
                const deadline=promise=>Promise.race([promise,new Promise((_,reject)=>setTimeout(()=>reject(new Error("quality screenshot timeout")),10000))]);
                const scene=cv.Scene.new();
                scene.setBackgroundColor(new Uint8Array([0,0,0]));
                scene.setCameraView(17,11,0,8,new Float32Array(3),38);
                scene.add(cv.Sphere.new(new Float32Array(3),1).color(new Uint8Array([255,255,255])));
                scene.setSilhouettes(true,new Uint8Array([255,0,255]),3,1);
                const viewer=cv.Viewer.new("quality");
                await viewer.render(scene);
                await new Promise(resolve=>{window.qualityReady=resolve;});
                // eframe learns the native display scale during its first frames.
                for (let i=0;i<120 && document.getElementById("quality").width!==193*dpr;i++) {
                    await new Promise(resolve=>requestAnimationFrame(resolve));
                }
                async function capture() {
                    const png=await deadline(viewer.takeScreenshot());
                    const bitmap=await createImageBitmap(new Blob([png],{type:"image/png"}));
                    const canvas=new OffscreenCanvas(bitmap.width,bitmap.height);
                    const ctx=canvas.getContext("2d");ctx.drawImage(bitmap,0,0);
                    const image=ctx.getImageData(0,0,bitmap.width,bitmap.height);bitmap.close();
                    return image;
                }
                const equal=(a,b)=>a.data.every((v,i)=>v===b.data[i]);
                function metrics(image) {
                    let partial=0,width=0;
                    for(let i=0;i<image.data.length;i+=4) {
                        if(image.data[i+3]>0 && Array.from(image.data.slice(i,i+3)).some(v=>v>0&&v<255))partial++;
                    }
                    for(let x=Math.floor(image.width/2);x<image.width;x++) {
                        const i=4*(Math.floor(image.height/2)*image.width+x);
                        width+=Math.max(0,image.data[i]-image.data[i+1])/255;
                    }
                    return {partial,width};
                }
                // Compare the same geometry on a fresh viewer and after a flat scene.
                const shaded=await capture();
                const defaultScene=scene.cloneScene();
                scene.setLighting(1,0,0,1,new Uint8Array([255,255,255]));
                await viewer.render(scene);
                const original=await capture();
                check(!equal(shaded,original),"flat lighting did not change the sphere");
                await viewer.render(defaultScene);
                check(equal(shaded,await capture()),"render inherited the previous scene's lighting");
                viewer.update(scene);
                check(equal(original,await capture()),"update lost explicit lighting");
                viewer.update(defaultScene);
                check(equal(shaded,await capture()),"update inherited the previous scene's lighting");
                defaultScene.free();
                scene.setOrthographic(true, 6);
                await viewer.render(scene);
                const ortho=await capture();
                const footprint=image=>image.data.reduce((n,v,i)=>n+Number(i%4===0 && v>128),0);
                check(footprint(ortho)>100 && !equal(original,ortho),"orthographic projection missing");
                scene.setCameraDistance(30);
                await viewer.render(scene);
                check(Math.abs(footprint(ortho)-footprint(await capture()))<10*dpr,"orthographic scale changed with distance");
                scene.setCameraDistance(8);
                scene.setOrthographic(false);
                await viewer.render(scene);
                check(original.width===193*dpr && original.height===127*dpr,"baseline canvas dimensions: "+JSON.stringify([original.width,original.height,dpr,devicePixelRatio]));
                viewer.setRenderOptions({});
                const defaults=await capture();
                check(equal(original,defaults),"explicit defaults changed pixels");
                const cases=[];
                for (const options of [
                    {renderScale:1,postAntialiasing:"smaa"},
                    {renderScale:2,postAntialiasing:"none"},
                    {renderScale:2,postAntialiasing:"smaa"},
                    {renderScale:1.5,postAntialiasing:"none"},
                ]) {
                    viewports.length=0;
                    viewer.setRenderOptions(options);
                    const image=await capture();
                    check(image.width===original.width && image.height===original.height,"quality changed screenshot dimensions");
                    check(viewports.some(([w,h])=>w===Math.ceil(image.width*options.renderScale)&&h===Math.ceil(image.height*options.renderScale)),"missing scaled render viewport");
                    const m=metrics(image);
                    check(m.partial>metrics(original).partial,"quality produced no smooth edge coverage");
                    check(Math.abs(m.width-3*dpr)<1.1,"quality changed logical outline width: "+m.width);
                    cases.push({options,...m});
                }
                viewer.setRenderOptions({});
                check(equal(original,await capture()),"restoring defaults changed pixels");
                viewer.setRenderOptions({renderScale:2,postAntialiasing:"smaa"});
                const previous=await capture();
                let rejected=0;const accepted=[];
                for(const options of [{renderScale:0},{renderScale:5},{renderScale:NaN},{renderScale:Infinity},{postAntialiasing:"fxaa"},{renderScale:"2"},{unexpected:true}]) {
                    try {viewer.setRenderOptions(options);accepted.push(options);} catch {rejected++;}
                }
                check(rejected===7,"invalid options were accepted: "+JSON.stringify(accepted));
                check(equal(previous,await capture()),"invalid options changed renderer state");
                viewer.setRenderOptions({renderScale:2,postAntialiasing:"smaa"});
                viewports.length=0;
                viewer.update(scene);
                await capture();
                check(viewports.some(([w])=>w===original.width*2),"scene update discarded render options");
                const animation=cv.Animation.new(0.05,-1n,false);animation.addFrame(scene);animation.addFrame(scene);
                await viewer.play(animation);viewports.length=0;await capture();
                check(viewports.some(([w])=>w===original.width*2),"animation discarded render options");
                await viewer.render(scene);
                scene.setTransparentBackground(true);
                scene.setSilhouettes(true,new Uint8Array([0,0,0]),3,1);
                viewer.update(scene);
                const alpha=await capture();
                check(alpha.data[3]===0,"SMAA changed empty transparent pixels");
                check(alpha.data.some((v,i)=>i%4===3&&v>0&&v<255),"SMAA did not preserve fractional alpha");
                const canvas=document.getElementById("quality");
                if(dpr===1) {
                    // CDP's emulated DPR does not apply to ResizeObserver's
                    // devicePixelContentBoxSize; test CSS resizing at native DPR.
                    canvas.style.width="221px";
                    for(let i=0;i<120 && canvas.width!==221;i++)await new Promise(resolve=>requestAnimationFrame(resolve));
                    viewports.length=0;
                    const resized=await capture();
                    check(resized.width===221 && resized.height===127,"resize changed canvas scaling");
                    check(viewports.some(([w])=>w===resized.width*2),"resize discarded quality targets");
                    canvas.style.width="193px";
                    for(let i=0;i<120 && canvas.width!==193;i++)await new Promise(resolve=>requestAnimationFrame(resolve));
                }
                viewer.close();viewer.free();animation.free();scene.free();
                const startup=cv.Viewer.new("quality",{renderScale:2,postAntialiasing:"smaa"});
                const fresh=cv.Scene.new();fresh.add(cv.Sphere.new(new Float32Array(3),1));
                viewports.length=0;await startup.render(fresh);
                await deadline(startup.takeScreenshot());
                const physicalWidth=document.getElementById("quality").width;
                check(viewports.some(([w])=>w===physicalWidth*2),"startup options not applied");
                const gl=document.getElementById("quality").getContext("webgl2");
                const glError=gl.getError();
                startup.close();startup.free();fresh.free();
                return {dpr,cases,glError};
            },{dpr});
            await page.waitForFunction(()=>typeof window.qualityReady==="function");
            const cdp=await page.context().newCDPSession(page);
            await cdp.send("Emulation.setDeviceMetricsOverride",{...page.viewportSize(),deviceScaleFactor:dpr,mobile:false});
            await page.evaluate(()=>window.qualityReady());
            const result=await rendering;
            await cdp.detach();
            assert.deepEqual(errors,[]);
            assert.equal(result.glError,0);
            console.log(JSON.stringify(result));
            await page.close();
        }
    } finally {
        if(browser)await browser.close();
        await new Promise(resolve=>server.close(resolve));
    }
});
