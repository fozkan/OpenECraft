// Short "Where does the cabinet stand?": the example "Electrical room" in 3D: the room with its
// walls, door and window, the line-up in it and the cable tray under the ceiling.
import { threeD, ROW, NO_WALLS_IN_FRONT, NO_CEILING } from "./walk.mjs";

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    view: { view: "window", from: [240, 196, 760, 490], to: [20, 480, 1040, 671] },
};
export const FOOTER = [1300, "openecraft.org"];
export const CAPTIONS = {
    hook: ["Where does the", "cabinet stand?"],
    room: ["Draw the room", "around it."],
    tray: ["Line-up and cable tray", "in their place."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The room in 3D, without the Messages pane.
export async function prepare(api) {
    await threeD(api, 9, ROW(1), [NO_WALLS_IN_FRONT, NO_CEILING]);
    await api.move(600, 600, 400);
    await api.sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-room-" + name) : null;

export async function play(api) {
    const { say, pull, glide, zoomAt, sleep } = api;
    await say("hook", async () => { await pull(600, 600, 630, 598, 1500); });
    await look(api, "hook");
    await say("room", async () => { await pull(630, 600, 700, 590, 2600); });
    await look(api, "room");
    await say("tray", async () => { await pull(700, 600, 640, 610, 3000); });
    await look(api, "tray");
    await say("end", async () => { await pull(640, 600, 610, 600, 2200); });
}
