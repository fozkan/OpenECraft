// Short "A whole technical room, in one project": the example "Building services with water
// supply and PV storage" in 3D: distribution, pumps, tanks, heat pump and batteries.
import { threeD, ROW, WHOLE_BUILDING, NO_WALLS_IN_FRONT, NO_CEILING } from "./walk.mjs";

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    view: { view: "window", from: [240, 196, 760, 490], to: [20, 480, 1040, 671] },
};
export const FOOTER = [1300, "openecraft.org"];
export const CAPTIONS = {
    hook: ["A whole technical room,", "in one project."],
    what: ["Power, water, heat", "and solar storage."],
    pipes: ["Cables and pipes,", "routed in 3D."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The building in 3D, without the Messages pane.
export async function prepare(api) {
    await threeD(api, 11, ROW(4), [WHOLE_BUILDING, NO_WALLS_IN_FRONT, NO_CEILING]);
    await api.move(600, 600, 400);
    await api.sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-services-" + name) : null;

export async function play(api) {
    const { say, pull, glide, zoomAt, sleep } = api;
    await say("hook", async () => { await pull(600, 600, 630, 598, 1500); });
    await look(api, "hook");
    await say("what", async () => { await pull(630, 600, 720, 590, 4000); });
    await look(api, "what");
    await say("pipes", async () => { await pull(720, 600, 650, 610, 3200); });
    await look(api, "pipes");
    await say("end", async () => { await pull(650, 600, 620, 600, 2200); });
}
