// Short "What changed since the last release?": the example "Revisions, review and
// change requests": the revision marks on the control page, then the window Compare
// and checkpoints with the differences to revision A.
import { near, openExample } from "./walk.mjs";

// A fitted page in the Review workspace, and the view the camera has of it.
const FIT = (x, y) => [320 + x * 1.567, 212 + y * 1.567];
const CHANGE = FIT(82, 84);
const P = near(FIT, CHANGE, 14);
// The workspace menu and Review in it; the pages of the left pane and the control page.
const [WORKSPACE, REVIEW, PAGES, CONTROL] = [[325, 12], [310, 140], [101, 160], [120, 279]];
// Project data > Revisions > Compare and checkpoints, its choice and Revision A there.
const [PROJECT_DATA, REVISIONS, COMPARE, WITH, REVISION_A] = [[430, 37], [592, 72], [650, 161], [540, 235], [488, 264]];

export const start = "page";
export const before = ["page"];
export const views = {
    page: async () => {},
    compare: async ({ tap, glide, sleep }) => {
        await tap(...PROJECT_DATA, 250);
        await sleep(400);
        await tap(...REVISIONS, 250);
        await sleep(600);
        await tap(...COMPARE, 250);
        await sleep(1500);
        await tap(...WITH, 250);
        await sleep(600);
        await tap(...REVISION_A, 250);
        await sleep(1200);
        await glide(700, 420, 300);
    },
};
export const PARTS = {
    page: { view: "page", from: [262, 236, 272, 170], to: [20, 420, 1040, 650] },
    list: { view: "compare", from: [314, 336, 420, 245], to: [20, 1100, 1040, 607] },
};
export const FOOTER = [1790, "openecraft.org"];
export const CAPTIONS = {
    hook: ["What changed since", "the last release?"],
    marks: ["Every change", "carries a mark."],
    list: ["Compared with revision A:", "seven differences."],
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
    await move(...P(112, 96), 400);
    await sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-compare-" + name) : null;

export async function play(api) {
    const { say, glide, show, sleep } = api;
    await say("hook", async () => { await glide(...P(104, 92), 1000); });
    await say("marks", async () => {
        await glide(...P(78, 62), 600);
        await sleep(400);
        await glide(...P(95, 70), 500);
        await sleep(400);
        await glide(...P(95, 82), 500);
    });
    await look(api, "marks");
    await say("list", async () => {
        await show("compare");
        await look(api, "window");
        await glide(420, 381, 500);
        await sleep(700);
        await glide(420, 446, 900);
        await sleep(500);
        await glide(430, 511, 700);
    });
    await look(api, "list");
    await say("end", async () => { await glide(470, 545, 1200); });
}
