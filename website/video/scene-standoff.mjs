// Short "A second plate, in front of the first": the cabinet of the example "Cabinet with a plate
// on stand-offs" in 3D: the relay on its own plate in front of the mounting plate.
import { threeD } from "./walk.mjs";

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    view: { view: "window", from: [225, 206, 600, 480], to: [20, 480, 1040, 832] },
};
export const FOOTER = [1460, "openecraft.org"];
export const CAPTIONS = {
    hook: ["A second plate,", "in front of the first."],
    levels: ["A plate on stand-offs,", "with rail and duct."],
    wires: ["Wires routed", "round the plate."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The cabinet in 3D, without the Messages pane.
export async function prepare(api) {
    await threeD(api, 18);
    await api.move(600, 620, 400);
    await api.sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-standoff-" + name) : null;

export async function play(api) {
    const { say, pull, glide, zoomAt, sleep } = api;
    await say("hook", async () => { await pull(600, 620, 640, 618, 1500); });
    await look(api, "hook");
    await say("levels", async () => { await pull(640, 620, 720, 612, 3000); });
    await look(api, "levels");
    await say("wires", async () => {
        await zoomAt(560, 420, 3);
        await glide(600, 640, 300);
        await pull(600, 640, 560, 640, 1800);
    });
    await look(api, "wires");
    await say("end", async () => { await pull(560, 640, 600, 642, 2200); });
}
