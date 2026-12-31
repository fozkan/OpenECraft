// Short "Two cabinets, side by side": the line-up of the example "Control cabinets in
// a line-up" in 3D: doors closed and open, a closer look at the routed wires.
import { openExample } from "./walk.mjs";

// The workspace menu stands behind the name of the page; Panel layout in it.
const [WORKSPACE, PANEL] = [[400, 12], [400, 65]];
// The button of the 3D view that opens and closes the doors.
const DOORS = [519, 194];

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    cabinets: { view: "window", from: [330, 215, 460, 460], to: [20, 420, 1040, 1040] },
};
export const FOOTER = [1640, "openecraft.org"];
export const CAPTIONS = {
    hook: ["Two cabinets,", "side by side."],
    doors: ["Doors closed: what", "the operator sees."],
    wires: ["Every wire", "routed in 3D."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The line-up in 3D, without the Messages pane.
export async function prepare(api) {
    const { click, move, drag, sleep } = api;
    await openExample(api, 8, 6000);
    await click(...WORKSPACE, 250);
    await sleep(700);
    await click(...PANEL, 250);
    await sleep(4000);
    // The Messages pane makes room for the view.
    await click(997, 597, 250);
    await sleep(600);
    await click(1032, 546, 250);
    await sleep(800);
    await click(930, 75, 250);
    await sleep(600);
    await click(934, 137, 250);
    await sleep(9000);
    await drag(600, 560, 620, 562);
    await move(600, 620, 400);
    await sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-bays-" + name) : null;

export async function play(api) {
    const { say, pull, tap, glide, zoomAt, sleep } = api;
    await say("hook", async () => { await pull(600, 620, 640, 618, 1500); });
    await look(api, "hook");
    await say("doors", async () => {
        await tap(...DOORS, 400);
        await pull(640, 620, 590, 620, 2000);
    });
    await look(api, "doors");
    await say("wires", async () => {
        await tap(...DOORS, 400);
        await zoomAt(620, 400, 5);
        await glide(600, 640, 300);
        await pull(600, 640, 630, 640, 1500);
    });
    await look(api, "wires");
    await say("end", async () => { await pull(630, 640, 660, 642, 2200); });
}
