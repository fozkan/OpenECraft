// Short "From one cabinet to a whole plant": the example "Plant with buildings, levels and a
// shaft" in 3D: the main building and the pump house with the cable trench between them.
import { threeD, ROW, WHOLE_BUILDING } from "./walk.mjs";

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    view: { view: "window", from: [240, 196, 760, 490], to: [20, 480, 1040, 671] },
};
export const FOOTER = [1300, "openecraft.org"];
export const CAPTIONS = {
    hook: ["From one cabinet", "to a whole plant."],
    buildings: ["Two buildings,", "levels, rooms, a shaft."],
    trench: ["A cable trench", "links them."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The site in 3D, without the Messages pane.
export async function prepare(api) {
    await threeD(api, 15, ROW(1), [WHOLE_BUILDING]);
    await api.zoomAt(610, 450, 5);
    await api.move(600, 600, 400);
    await api.sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-plant-" + name) : null;

export async function play(api) {
    const { say, pull, glide, zoomAt, sleep } = api;
    await say("hook", async () => { await pull(600, 600, 630, 598, 1500); });
    await look(api, "hook");
    await say("buildings", async () => { await pull(630, 600, 710, 590, 3200); });
    await look(api, "buildings");
    await say("trench", async () => { await pull(710, 600, 650, 612, 3000); });
    await look(api, "trench");
    await say("end", async () => { await pull(650, 600, 620, 600, 2200); });
}
