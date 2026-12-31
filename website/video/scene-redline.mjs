// Short "Mark the change on the drawing": the control page of the example "Revisions,
// review and change requests" in the Review workspace: the red cloud and the comment of
// the customer, the answer in green, the revision marks.
import { near, openExample } from "./walk.mjs";

// A fitted page in the Review workspace, and the view the camera has of it: near the
// second start button.
const FIT = (x, y) => [320 + x * 1.567, 212 + y * 1.567];
const CHANGE = FIT(82, 84);
const P = near(FIT, CHANGE, 14);
// The workspace menu and Review in it; the pages of the left pane and the control page.
const [WORKSPACE, REVIEW, PAGES, CONTROL] = [[325, 12], [310, 140], [101, 160], [120, 279]];

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    page: { view: "window", from: [268, 232, 360, 270], to: [20, 480, 1040, 780] },
};
export const FOOTER = [1400, "openecraft.org"];
export const CAPTIONS = {
    hook: ["A change request?", "Mark it on the drawing."],
    cloud: ["A red cloud", "and a comment."],
    answer: ["The answer in green:", "button added."],
    marks: ["Triangles mark", "what is new."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The control page in the Review workspace, near the change.
export async function prepare(api) {
    const { click, move, zoomAt, sleep } = api;
    await openExample(api, 7, 6000);
    await click(...WORKSPACE, 250);
    await sleep(700);
    await click(...REVIEW, 250);
    await sleep(2500);
    await click(...PAGES, 250);
    await sleep(700);
    await click(...CONTROL, 250);
    await sleep(1200);
    await click(211, 37, 250);
    await sleep(500);
    await click(34, 75, 250);
    await sleep(800);
    await zoomAt(...CHANGE, 14);
    await move(...P(108, 112), 400);
    await sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-redline-" + name) : null;

export async function play(api) {
    const { say, glide, sleep } = api;
    await say("hook", async () => { await glide(...P(110, 98), 1200); });
    await look(api, "hook");
    await say("cloud", async () => {
        await glide(...P(36, 62), 900);
        await sleep(900);
        await glide(...P(102, 61), 900);
    });
    await look(api, "cloud");
    await say("answer", async () => {
        await glide(...P(92, 80), 800);
        await sleep(900);
        await glide(...P(106, 102), 800);
    });
    await look(api, "answer");
    await say("marks", async () => {
        await glide(...P(78, 62), 700);
        await sleep(500);
        await glide(...P(95, 70), 500);
        await sleep(400);
        await glide(...P(95, 82), 500);
        await sleep(400);
        await glide(...P(78, 91), 500);
    });
    await say("end", async () => { await glide(...P(108, 114), 1200); });
}
