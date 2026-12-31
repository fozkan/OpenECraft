// The video "revisions": a walk through the seventh example project: a released
// revision with locked pages, a change request, the comments and the redlining of the
// review, the revision marks, the comparison with revision A and the revision overview.
// Its steps, for record.mjs; its texts are revisions.json.
import { near, walk, openExample, TAB_Y, VIEW, FIT_PAGE } from "./walk.mjs";

// A fitted page in the Schematic workspace and in the Review workspace, both without
// the Messages pane.
const FIT = (x, y) => [320 + x * 1.567, 212 + y * 1.567];
const REVIEW = (x, y) => [320 + x * 1.567, 212 + y * 1.567];
// The workspace menu and its entry Review.
const [WORKSPACE, REVIEW_ENTRY] = [[325, 12], [310, 140]];
// The Review workspace: the tabs of its middle, the tabs of its left pane (the pane
// Review from either, the pages only while Review is in front: the tab in front is
// written out and moves the others), the pages of the navigator.
const [PAGE_TAB, REVISIONS_TAB, REQUESTS_TAB] = [[285, 160], [342, 160], [448, 160]];
const [REVIEW_PANE, PAGES_PANE] = [[13, 160], [101, 160]];
const PAGE = { 3: [120, 279], 9: [100, 485] };
// Project data > Revisions > Compare and checkpoints, its choice and Revision A there,
// and the cross of the window.
const [PROJECT_DATA, REVISIONS, COMPARE, WITH, REVISION_A, CLOSE] = [430, [592, 72], [650, 161], [540, 235], [488, 264], [1246, 157]];
// Where the page is looked at: the second start button.
const CHANGE = REVIEW(82, 84);

export async function prepare(api) {
    if (api.mode === "check") await api.shot("check-ready");
}

export async function play(api) {
    const { tap, said, before, point } = walk(api);
    const { say, move, sleep, zoomAt, shot, mode, lengths } = api;
    const check = async name => { if (mode === "check") { await sleep(400); await shot("check-" + name); } };
    // The places of the window, shown one after the other like those of a page.
    const window = (x, y) => [x, y];
    const fit = async () => {
        await tap(VIEW, TAB_Y);
        await sleep(200);
        await tap(...FIT_PAGE);
        await sleep(400);
    };
    await say("intro", async () => {
        await move(480, 300, 800);
        await sleep(4500);
        await move(800, 420, 900);
        await sleep(4500);
        await move(600, 520, 800);
    });
    await say("open", async () => {
        const until = said("open");
        await openExample(api, 7, 2500);
        await move(640, 420, 400);
        await before(until, lengths.open * 1000 * 0.72);
        await point(window, [[480, 214, 5], [1023, 497, 3], [...FIT(165, 263), 4]], until);
    });
    await check("open");
    await say("revisions", async () => {
        const until = said("revisions");
        await tap(...WORKSPACE);
        await sleep(500);
        await tap(...REVIEW_ENTRY);
        await sleep(1500);
        await tap(...REVISIONS_TAB);
        await point(window, [[352, 221, 3], [352, 245, 3], [480, 320, 4], [330, 464, 4], [334, 539, 4]], until);
    });
    await check("revisions");
    await say("request", async () => {
        const until = said("request");
        await tap(...REQUESTS_TAB);
        await sleep(600);
        await tap(410, 243);
        await point(window, [[420, 262, 2], [790, 262, 5], [690, 237, 2], [710, 417, 2], [710, 442, 2], [710, 467, 2], [690, 492, 2], [640, 541, 3]], until);
    });
    await check("request");
    const view = near(REVIEW, CHANGE, 14);
    await say("page", async () => {
        const until = said("page");
        await tap(...PAGE_TAB);
        await tap(...PAGES_PANE);
        await sleep(400);
        await tap(...PAGE[3]);
        await sleep(600);
        await fit();
        await zoomAt(...CHANGE, 14);
        await point(view, [[64, 50, 2], [36, 62, 3], [101, 59, 4], [70, 76, 2], [91, 78, 5], [104, 101, 5]], until);
    });
    await check("page");
    await say("marks", async () => {
        const until = said("marks");
        await point(view, [[78, 63, 4], [94, 70, 3], [94, 81, 3], [78, 90, 4]], until);
    });
    await check("marks");
    await say("comments", async () => {
        const until = said("comments");
        await tap(...REVIEW_PANE);
        await point(window, [[110, 282, 2], [110, 322, 5], [...view(132, 127), 3], [124, 409, 3], [128, 436, 3]], until);
    });
    await check("comments");
    await say("compare", async () => {
        const until = said("compare");
        await tap(PROJECT_DATA, TAB_Y);
        await sleep(300);
        await tap(...REVISIONS);
        await sleep(500);
        await tap(...COMPARE);
        await sleep(1200);
        await tap(...WITH);
        await sleep(500);
        await tap(...REVISION_A);
        await sleep(600);
        await point(window, [[400, 354, 3], [420, 381, 2], [400, 446, 3], [420, 511, 2], [450, 537, 3], [636, 354, 4]], until);
    });
    await check("compare");
    await say("overview", async () => {
        const until = said("overview");
        await tap(...CLOSE);
        await tap(...PAGES_PANE);
        await sleep(400);
        await tap(...PAGE[9]);
        await sleep(700);
        await fit();
        await zoomAt(...REVIEW(40, 20), 12);
        await move(560, 420, 500);
        await before(until);
    });
    await check("overview");
    await say("outro", async () => {
        await sleep(800);
        await tap(...PAGE[3]);
        await sleep(500);
        await fit();
        await move(820, 600, 800);
    });
    await check("end");
}
