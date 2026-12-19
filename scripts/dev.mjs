#!/usr/bin/env node
// Runs Overseer in dev mode without hot reloading: the app only reloads when asked, and only
// while League isn't in a ready check, champ select or a game.
//
//   node scripts/dev.mjs           start: Vite (no HMR) plus the app, then wait for reloads
//   node scripts/dev.mjs reload    ask the running one to rebuild and restart the app
//   node scripts/dev.mjs status    print whether now would be a safe time
//
// A reload builds first, while the old app keeps running (the app runs from a copy of the
// build, so cargo can overwrite its own output). Only once the build is done and League is in a
// safe phase is the old app stopped and the new one started. A failed build keeps the old app.

import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import http from "node:http";
import https from "node:https";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TAURI = path.join(ROOT, "src-tauri");
const BUILD = path.join(TAURI, "target", "debug");
const RUN = path.join(TAURI, "target", "dev-run");
const TRIGGER = path.join(RUN, "reload");
const LOCKFILE = process.env.LEAGUE_LOCKFILE ?? "C:/Riot Games/League of Legends/lockfile";

// Phases where a restart could cost an accept, a pick or a ban, or a recording.
const BUSY_PHASES = new Set([
    "ReadyCheck",
    "ChampSelect",
    "GameStart",
    "InProgress",
    "Reconnect",
    "WaitingForStats",
    "PreEndOfGame",
]);

const log = (...a) => console.log(`[dev ${new Date().toLocaleTimeString()}]`, ...a);
const sleep = ms => new Promise(r => setTimeout(r, ms));

function lcuPhase() {
    let parts;
    try {
        parts = fs.readFileSync(LOCKFILE, "utf8").split(":");
    } catch {
        return Promise.resolve("ClientClosed");
    }
    const [, , port, password] = parts;
    return new Promise(resolve => {
        const req = https.get(
            {
                host: "127.0.0.1",
                port,
                path: "/lol-gameflow/v1/gameflow-phase",
                rejectUnauthorized: false,
                auth: `riot:${password}`,
                timeout: 3000,
            },
            res => {
                let body = "";
                res.on("data", d => (body += d));
                res.on("end", () => {
                    try {
                        resolve(JSON.parse(body));
                    } catch {
                        resolve("Unknown");
                    }
                });
            },
        );
        req.on("timeout", () => req.destroy());
        req.on("error", () => resolve("Unknown"));
    });
}

/** The in-game API answers only while a game is running, whatever the client says. */
function gameRunning() {
    return new Promise(resolve => {
        const req = https.get(
            {
                host: "127.0.0.1",
                port: 2999,
                path: "/liveclientdata/gamestats",
                rejectUnauthorized: false,
                timeout: 1500,
            },
            res => {
                res.resume();
                resolve(true);
            },
        );
        req.on("timeout", () => req.destroy());
        req.on("error", () => resolve(false));
    });
}

function processRunning(image) {
    try {
        return execFileSync("tasklist", ["/FI", `IMAGENAME eq ${image}`, "/NH"], { encoding: "utf8" })
            .toLowerCase()
            .includes(image.toLowerCase());
    } catch {
        return false;
    }
}

/**
 * Whether an ffmpeg that writes a file is running. Analysis scripts that only read frames
 * (output to stdout, "-") don't count: stopping Overseer can't break their output.
 */
function ffmpegRunning() {
    if (!processRunning("ffmpeg.exe")) return false;
    try {
        const out = execFileSync(
            "powershell",
            [
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"name='ffmpeg.exe'\" | ForEach-Object { $_.CommandLine }",
            ],
            { encoding: "utf8" },
        );
        return out
            .split(/\r?\n/)
            .map(s => s.trim())
            .filter(Boolean)
            .some(line => !/\s-$/.test(line));
    } catch {
        return true;
    }
}

/** Why now is not a good time to restart, or null when it is. */
async function busyReason() {
    if (await gameRunning()) return "a game is running";
    if (processRunning("League of Legends.exe")) return "the game is still open";
    // the recorder runs from the start of a game until its video is saved: stopping Overseer
    // before then leaves an mp4 that won't play
    if (processRunning("extprocess_recorder.exe")) return "the recorder is saving a video";
    const phase = await lcuPhase();
    if (BUSY_PHASES.has(phase)) return `the client is in ${phase}`;
    if (phase === "Unknown") return "the client isn't answering";
    if (ffmpegRunning()) return "ffmpeg is editing a video";
    return null;
}

function run(cmd, args, opts = {}) {
    return new Promise(resolve => {
        const p = spawn(cmd, args, { stdio: "inherit", ...opts });
        p.on("exit", code => resolve(code === 0));
    });
}

function killTree(child) {
    if (!child || child.exitCode !== null) return;
    try {
        execFileSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {}
}

/** Copies, retrying while Windows still holds the file of the app that was just stopped. */
async function copyWhenFree(from, to) {
    for (let i = 0; ; i++) {
        try {
            fs.copyFileSync(from, to);
            return;
        } catch (e) {
            if (!["EBUSY", "EPERM"].includes(e.code) || i >= 40) throw e;
            await sleep(250);
        }
    }
}

async function copyBuild() {
    fs.mkdirSync(RUN, { recursive: true });
    for (const f of ["overseer.exe", "overseer_lib.dll"]) {
        const from = path.join(BUILD, f);
        if (fs.existsSync(from)) await copyWhenFree(from, path.join(RUN, f));
    }
    const libobs = path.join(RUN, "libobs");
    if (!fs.existsSync(libobs) && fs.existsSync(path.join(BUILD, "libobs"))) {
        fs.cpSync(path.join(BUILD, "libobs"), libobs, { recursive: true });
    }
    // the live overlay's ONNX Runtime loads its GPU providers from beside the exe (ort copies them
    // into the build folder); refresh them when a build brings new ones
    for (const f of fs.readdirSync(BUILD).filter(f => /^(onnxruntime_providers_(shared|cuda)|DirectML)\.dll$/i.test(f))) {
        const from = path.join(BUILD, f);
        const to = path.join(RUN, f);
        if (!fs.existsSync(to) || fs.statSync(to).size !== fs.statSync(from).size) await copyWhenFree(from, to);
    }
    // Whisper built for the GPU loads CUDA's runtime: put it beside the exe, so the app starts
    // whatever PATH it was started with
    for (const f of cudaDlls()) {
        const to = path.join(RUN, path.basename(f));
        if (!fs.existsSync(to)) fs.copyFileSync(f, to);
    }
}

/** CUDA's runtime DLLs, when the toolkit is installed (CUDA 13 keeps them in bin\\x64). */
function cudaDlls() {
    const roots = [];
    if (process.env.CUDA_PATH) roots.push(process.env.CUDA_PATH);
    const base = path.join(process.env.ProgramFiles ?? "C:\\Program Files", "NVIDIA GPU Computing Toolkit", "CUDA");
    if (fs.existsSync(base)) for (const v of fs.readdirSync(base).sort().reverse()) roots.push(path.join(base, v));
    for (const root of roots) {
        for (const dir of [path.join(root, "bin", "x64"), path.join(root, "bin")]) {
            if (!fs.existsSync(dir)) continue;
            const dlls = fs.readdirSync(dir).filter(f => /^(cudart64|cublas64|cublasLt64)_\d+\.dll$/i.test(f));
            if (dlls.length >= 3) return dlls.map(f => path.join(dir, f));
        }
    }
    return [];
}

/** Asks Vite for one page and waits up to `timeout` ms for all of it; false on any failure. */
function fetchPage(url, timeout) {
    return new Promise(resolve => {
        const req = http.get(url, { timeout }, res => {
            res.resume();
            res.on("end", () => resolve(res.statusCode === 200));
        });
        req.on("timeout", () => req.destroy());
        req.on("error", () => resolve(false));
    });
}

/**
 * Loads the app shell once, so Vite compiles it while cargo builds and the window's first load
 * finds a warm server rather than a white page.
 */
async function warmVite() {
    const started = Date.now();
    while (Date.now() - started < 180_000) {
        if (await fetchPage("http://localhost:1420/", 120_000)) {
            log(`Vite warmed up in ${((Date.now() - started) / 1000).toFixed(1)} s`);
            return;
        }
        await sleep(500);
    }
    log("Vite didn't answer in 3 minutes: starting the app anyway");
}

let app = null;
/** Vite asked the page to reload; without HMR only a restart of the app gets it there. */
let pageStale = false;

function startApp() {
    log("Starting Overseer");
    app = spawn(path.join(RUN, "overseer.exe"), [], { cwd: RUN, stdio: "inherit" });
    const me = app;
    app.on("exit", code => {
        if (app === me) log(`Overseer exited (${code}). Run a reload to start it again.`);
    });
}

async function waitUntilSafe() {
    let said = null;
    for (;;) {
        const reason = await busyReason();
        if (!reason) return;
        if (reason !== said) log(`Waiting to restart: ${reason}`);
        said = reason;
        await sleep(5000);
    }
}

async function restartApp() {
    await waitUntilSafe();
    if (app && app.exitCode === null) {
        log("Stopping Overseer");
        const old = app;
        app = null;
        killTree(old);
        await sleep(500);
    }
    try {
        await copyBuild();
    } catch (e) {
        log(`Couldn't copy the new build (${e.code ?? e.message}): starting the previous one.`);
    }
    startApp();
}

async function reload() {
    log("Building…");
    if (!(await run("cmd", ["/c", path.join(ROOT, "scripts", "cargo-build.cmd")], { cwd: TAURI }))) {
        log("Build failed: the running app is unchanged.");
        return;
    }
    await restartApp();
}

function otherOverseerRunning() {
    try {
        const out = execFileSync(
            "powershell",
            ["-NoProfile", "-Command", "Get-Process overseer -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Path"],
            { encoding: "utf8" },
        );
        return out
            .split(/\r?\n/)
            .map(s => s.trim())
            .filter(p => p && !path.resolve(p).startsWith(path.resolve(RUN)));
    } catch {
        return [];
    }
}

async function main() {
    const others = otherOverseerRunning();
    if (others.length) {
        log("Another Overseer is running and would act in champ select too. Close it first:");
        others.forEach(p => log("  " + p));
        process.exit(1);
    }

    fs.mkdirSync(RUN, { recursive: true });
    fs.rmSync(TRIGGER, { force: true });

    log("Starting Vite without hot reload");
    const vite = spawn(process.execPath, [path.join(ROOT, "node_modules", "vite", "bin", "vite.js"), "dev"], {
        cwd: ROOT,
        stdio: ["inherit", "pipe", "inherit"],
        env: { ...process.env, OVERSEER_NO_HMR: "1" },
    });
    vite.stdout.on("data", d => {
        process.stdout.write(d);
        if (/optimized dependencies changed\. reloading/.test(String(d))) {
            log("Vite wants the page reloaded: restarting Overseer when it's safe");
            pageStale = true;
        }
    });
    const stop = () => {
        killTree(app);
        killTree(vite);
        process.exit(0);
    };
    process.on("SIGINT", stop);
    process.on("SIGTERM", stop);

    const warm = warmVite();
    log("Building…");
    if (await run("cmd", ["/c", path.join(ROOT, "scripts", "cargo-build.cmd")], { cwd: TAURI })) {
        await warm;
        await restartApp();
    } else {
        log("Build failed: run a reload once it's fixed.");
    }

    for (;;) {
        await sleep(1000);
        if (fs.existsSync(TRIGGER)) {
            fs.rmSync(TRIGGER, { force: true });
            pageStale = false;
            await reload();
        } else if (pageStale) {
            pageStale = false;
            await restartApp();
        }
    }
}

const cmd = process.argv[2];
if (cmd === "reload") {
    fs.mkdirSync(RUN, { recursive: true });
    fs.writeFileSync(TRIGGER, String(Date.now()));
    console.log("Reload requested: it builds now and restarts when League is in a safe phase.");
} else if (cmd === "status") {
    const reason = await busyReason();
    console.log(reason ? `Busy: ${reason}` : "Safe to restart now.");
} else {
    await main();
}
