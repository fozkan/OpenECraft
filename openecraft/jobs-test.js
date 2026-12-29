// The check job of the web editor measured in a headless browser (roadmap 1.6): the built
// page (openecraft/dist, `trunk build --release`) served here, Chrome (or Edge) driven over
// its DevTools pipe, no packages. `node openecraft/jobs-test.js` (CI job `web`); CHROME
// names the browser, JOBS_PAGES the pages of the project (sample::bench_project).
//
// First the editor itself has to start: it takes the loading screen away and draws without
// a panic. The module answers the probe below also when the editor hangs at its start, as in
// 0.1.8, which called a function of the system that browsers do not have.
//
// On the page, the editor's JobWorker (the probe `JobProbe` of main.rs) checks the project:
// once with a new worker, once with the warm one; meanwhile every frame of the page is
// timed. Then a job is cancelled half way and the time until the page draws its next frame
// is taken, and a last job shows that the worker starts again after a cancel. Fails when a
// frame waited longer than MAX_FRAME_MS while the worker checked, or when the cancel took
// MAX_CANCEL_MS or more (the done-when of 1.6).
"use strict";
const fs = require("fs");
const http = require("http");
const os = require("os");
const path = require("path");
const { spawn } = require("child_process");

const PAGES = Number(process.env.JOBS_PAGES || 100);
// The page answers input within this time while the worker checks: the long task of the
// browser (50 ms, what delays input noticeably).
const MAX_FRAME_MS = 50;
const MAX_CANCEL_MS = 100;
const DIST = path.join(__dirname, "dist");
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json",
    ".svg": "image/svg+xml", ".css": "text/css", ".tsv": "text/plain; charset=utf-8" };

function browser() {
    if (process.env.CHROME) return process.env.CHROME;
    const found = [
        "C:/Program Files/Google/Chrome/Application/chrome.exe",
        "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser",
    ].find(p => fs.existsSync(p));
    if (!found) throw new Error("no Chrome found: set CHROME");
    return found;
}

function serve() {
    const server = http.createServer((req, res) => {
        const name = decodeURIComponent(new URL(req.url, "http://x").pathname);
        const file = path.join(DIST, name.endsWith("/") ? name + "index.html" : name);
        if (!file.startsWith(DIST) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
            res.writeHead(404).end();
            return;
        }
        res.writeHead(200, { "Content-Type": TYPES[path.extname(file)] || "application/octet-stream" });
        fs.createReadStream(file).pipe(res);
    });
    return new Promise(done => server.listen(0, "127.0.0.1", () => done(server)));
}

// The DevTools protocol over the pipe of --remote-debugging-pipe: JSON messages ended by NUL.
function devtools(chrome) {
    const [, , , input, output] = chrome.stdio;
    let next = 0, buffer = "";
    const waiting = new Map();
    // A browser that ends early answers nothing more.
    chrome.on("exit", code => {
        for (const call of waiting.values()) call.fail(new Error(`the browser ended (${code})`));
        waiting.clear();
    });
    // Decodes a character split over two chunks.
    output.setEncoding("utf8");
    output.on("data", chunk => {
        buffer += chunk;
        let end;
        while ((end = buffer.indexOf("\0")) >= 0) {
            const message = JSON.parse(buffer.slice(0, end));
            buffer = buffer.slice(end + 1);
            const call = waiting.get(message.id);
            if (!call) continue;
            waiting.delete(message.id);
            message.error ? call.fail(new Error(JSON.stringify(message.error))) : call.done(message.result);
        }
    });
    return (method, params = {}, sessionId) => new Promise((done, fail) => {
        const id = ++next;
        waiting.set(id, { done, fail });
        input.write(JSON.stringify({ id, method, params, sessionId }) + "\0");
    });
}

// Runs on the page before its scripts: keeps the panics and the errors nothing caught.
function watch() {
    window.startErrors = [];
    const { error } = console;
    console.error = (...said) => {
        if (String(said[0]).includes("panicked at")) window.startErrors.push(said.join(" "));
        error.apply(console, said);
    };
    window.addEventListener("error", e => { if (e.error) window.startErrors.push(String(e.error)); });
}

// Runs on the page (Runtime.evaluate): the measurement, its numbers as the result.
async function measure(pages) {
    const sleep = ms => new Promise(r => setTimeout(r, ms));
    const frame = () => new Promise(r => requestAnimationFrame(r));
    // main.rs removes the loading screen once the editor runs.
    const started = () => window.wasmBindings && !document.getElementById("loading");
    for (let i = 0; !started() && !window.startErrors.length && i < 600; i++) await sleep(100);
    const running = started();
    // The editor checks its own project at the start: let it settle.
    await sleep(2000);
    if (!running || window.startErrors.length) throw new Error("the editor did not start: " + (window.startErrors.join("\n") || "it still loads"));
    const B = window.wasmBindings;
    const probe = new B.JobProbe(pages);
    let t = performance.now();
    const inputBytes = probe.write_input();
    const inputMs = performance.now() - t;
    // The longest wait between two frames from `start` on while `until` is not done.
    async function frames(until, start) {
        let last = start, longest = 0, count = 0, done = false;
        until.then(() => done = true, () => done = true);
        while (!done) {
            const now = await frame();
            longest = Math.max(longest, now - last);
            last = now;
            count++;
        }
        return { longest, count };
    }
    async function answered() {
        let n;
        while ((n = probe.answer()) === undefined) await sleep(5);
        return n;
    }
    async function run() {
        // A frame of the editor waiting since the work before has the time of before it.
        await frame();
        await frame();
        const start = performance.now();
        probe.start();
        const job = answered();
        // From before the job was sent: sending it is work of the page too.
        const timed = await frames(job, start);
        return { ms: performance.now() - start, issues: await job, frames: timed };
    }
    const cold = await run();
    const warm = await run();
    probe.start();
    await sleep(warm.ms / 2);
    // An answer that is already there leaves nothing to cancel (`checking` counts it too).
    const checkingBefore = probe.answer() === undefined && probe.checking();
    t = performance.now();
    probe.cancel();
    const cancelCallMs = performance.now() - t;
    await frame();
    const cancelMs = performance.now() - t;
    const checkingAfter = probe.checking();
    const again = await run();
    return { pages, inputBytes, inputMs, cold, warm, checkingBefore, cancelCallMs, cancelMs, checkingAfter, again };
}

// Waits until the page of `url` is there: before, its scripts run on the blank page it replaces.
async function loaded(send, sessionId, url) {
    for (let i = 0; i < 600; i++) {
        const { result } = await send("Runtime.evaluate", { expression: "document.body && window.startErrors ? location.href : ''", returnByValue: true }, sessionId);
        if (result?.value === url) return;
        await new Promise(done => setTimeout(done, 100));
    }
    throw new Error(`${url} did not load`);
}

async function main() {
    if (!fs.existsSync(path.join(DIST, "index.html"))) throw new Error(`no ${DIST}/index.html: run trunk build --release in openecraft first`);
    const server = await serve();
    const url = `http://127.0.0.1:${server.address().port}/`;
    const profile = fs.mkdtempSync(path.join(os.tmpdir(), "openecraft-jobs-"));
    const chrome = spawn(browser(), ["--headless=new", "--remote-debugging-pipe", "--no-first-run", "--no-default-browser-check",
        "--enable-unsafe-swiftshader", "--window-size=1280,800", `--user-data-dir=${profile}`,
        // The sandbox of Chrome needs user namespaces, which Ubuntu 24.04 keeps from programs.
        ...(process.platform === "linux" ? ["--no-sandbox"] : []), "about:blank"],
        { stdio: ["ignore", "ignore", "pipe", "pipe", "pipe"] });
    let log = "";
    chrome.stderr.on("data", d => log += d);
    const send = devtools(chrome);
    const timeout = setTimeout(() => { console.error(log.slice(-4000)); console.error("FAIL: no result within 10 minutes"); chrome.kill(); process.exit(1); }, 600000);
    let result;
    try {
        const { targetId } = await send("Target.createTarget", { url: "about:blank" });
        const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
        await send("Page.enable", {}, sessionId);
        await send("Page.addScriptToEvaluateOnNewDocument", { source: `(${watch})()` }, sessionId);
        await send("Page.navigate", { url }, sessionId);
        await loaded(send, sessionId, url);
        const answer = await send("Runtime.evaluate", { expression: `(${measure})(${PAGES})`, awaitPromise: true, returnByValue: true }, sessionId);
        if (answer.exceptionDetails) throw new Error(answer.exceptionDetails.exception?.description || answer.exceptionDetails.text);
        result = answer.result.value;
    } catch (error) {
        console.error(log.slice(-4000));
        throw error;
    } finally {
        clearTimeout(timeout);
        const ended = new Promise(done => chrome.exitCode === null && chrome.signalCode === null ? chrome.once("exit", done) : done());
        chrome.kill();
        server.close();
        await ended;
        // Processes of the browser may still hold files of the profile for a moment.
        try { fs.rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }); } catch { /* left in the temporary folder */ }
    }
    const r = result, f = x => x.toFixed(1);
    console.log(`project: ${r.pages} pages, check input ${(r.inputBytes / 1e6).toFixed(1)} MB written in ${f(r.inputMs)} ms on the page's thread`);
    for (const [name, run] of [["new worker", r.cold], ["warm worker", r.warm], ["after cancel", r.again]])
        console.log(`check (${name}): ${f(run.ms)} ms, ${run.issues} issues, ${run.frames.count} frames, longest frame ${f(run.frames.longest)} ms`);
    console.log(`cancel: ${f(r.cancelCallMs)} ms in the call, ${f(r.cancelMs)} ms to the next frame`);
    const failures = [];
    for (const run of [r.cold, r.warm, r.again])
        if (run.frames.longest > MAX_FRAME_MS) failures.push(`a frame waited ${f(run.frames.longest)} ms while the worker checked (limit ${MAX_FRAME_MS} ms)`);
    if (r.warm.frames.count < 10) failures.push(`the check took only ${r.warm.frames.count} frames: too short to measure (JOBS_PAGES)`);
    if (!r.checkingBefore || r.checkingAfter) failures.push("the job was not running before the cancel or still after it");
    if (r.cancelMs >= MAX_CANCEL_MS) failures.push(`the cancel took ${f(r.cancelMs)} ms (limit ${MAX_CANCEL_MS} ms)`);
    for (const failure of failures) console.error("FAIL: " + failure);
    return failures.length === 0;
}

// A busy machine misses the times now and then: they are measured up to three times. An
// editor that does not start fails at once.
async function attempts() {
    for (let i = 0; i < 3; i++) if (await main()) return 0;
    return 1;
}

attempts().then(code => process.exit(code), error => { console.error(error); process.exit(1); });
