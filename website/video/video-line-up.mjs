// The video "line-up": a walk through the eighth example project: the pump station in
// two bayed enclosures: the mounting plate, the cabinets in 3D with their doors and
// routed wires, the properties of an enclosure, the reports of duct fill, climate and
// routing, and the mounting layout page. Its steps, for record.mjs; its texts are
// line-up.json.
import { near, walk, openExample, TAB_Y, VIEW, FIT_PAGE } from "./walk.mjs";

// A fitted page in the Schematic workspace without the Messages pane.
const FIT = (x, y) => [320 + x * 1.567, 212 + y * 1.567];
// The workspace menu and its entries: it stands behind the name of the page, farther
// right with a long name, and this place is in it with a short one too.
const [WORKSPACE, SCHEMATIC, PANEL] = [[400, 12], [400, 40], [400, 65]];
// The cover sheet in the navigator.
const COVER = [110, 252];
// The Panel layout workspace: the menu View of its ribbon tab with the 3D view, the
// button of the 3D view that opens and closes the doors, the middle of the view.
const [VIEW_MENU, VIEW_3D, DOORS, MIDDLE] = [[930, 75], [934, 137], [519, 194], [620, 440]];
// The Messages pane of a workspace: its menu and Close in it.
const [PANE_MENU, PANE_CLOSE] = [[997, 597], [1032, 546]];
// File and Close project in it.
const [FILE, CLOSE_PROJECT] = [[24, 37], [82, 360]];
// The navigator after the wheel has moved it: the reports and the mounting layout.
const PAGE = { 6.8: [110, 448], 6.9: [110, 474], 6.11: [110, 526], 7.1: [150, 627] };
// Where a report has its table.
const TABLE = [380, 270];

// Before the camera starts: the Panel layout workspace without its Messages pane (the
// panes of a workspace are its own), then no project again and the welcome page from
// its top.
export async function prepare(api) {
    const { tap } = walk(api);
    const { sleep, scroll, move, shot, mode } = api;
    await openExample(api, 8, 6000);
    await tap(...WORKSPACE);
    await sleep(600);
    await tap(...PANEL);
    await sleep(4000);
    await tap(...PANE_MENU);
    await sleep(600);
    await tap(...PANE_CLOSE);
    await sleep(800);
    if (mode === "check") await shot("check-panel-ready");
    await tap(...WORKSPACE);
    await sleep(600);
    await tap(...SCHEMATIC);
    await sleep(2500);
    await tap(...FILE);
    await sleep(900);
    await tap(...CLOSE_PROJECT);
    await sleep(2500);
    await scroll(650, 450, -3000, 60);
    await move(640, 420, 300);
    if (mode === "check") await shot("check-ready");
}

export async function play(api) {
    const { tap, said, before, point } = walk(api);
    const { say, move, drag, sleep, zoomAt, scroll, shot, mode, lengths } = api;
    const check = async name => { if (mode === "check") { await sleep(400); await shot("check-" + name); } };
    const window = (x, y) => [x, y];
    const fit = async () => {
        await tap(VIEW, TAB_Y);
        await sleep(200);
        await tap(...FIT_PAGE);
        await sleep(400);
    };
    const workspace = async (entry, wait) => {
        await tap(...WORKSPACE);
        await sleep(500);
        await tap(...entry);
        await sleep(wait);
    };
    // A report page, with its table near: the view stays when the next page is shown.
    const report = async (place, first) => {
        await tap(...place);
        await sleep(500);
        if (first) {
            await fit();
            await zoomAt(...TABLE, 10);
        }
        await move(600, 420, 400);
    };
    await say("intro", async () => {
        await move(480, 300, 800);
        await sleep(5000);
        await move(800, 420, 900);
        await sleep(5000);
        await move(600, 520, 800);
    });
    await say("open", async () => {
        const until = said("open");
        await openExample(api, 8, 1800);
        await tap(...COVER);
        await move(640, 380, 400);
        await before(until, lengths.open * 1000 * 0.62);
        await point(window, [[...FIT(210, 80), 3], [140, 396, 2], [120, 601, 3], [120, 653, 3]], until);
    });
    await check("open");
    await say("layout", async () => {
        const until = said("layout");
        await workspace(PANEL, 2500);
        await move(620, 300, 500);
        await point(window, [[620, 260, 3], [620, 330, 2], [600, 420, 3], [90, 222, 2], [100, 248, 2], [70, 465, 2], [70, 546, 3]], until);
    });
    await check("layout");
    await say("threed", async () => {
        const until = said("threed");
        await tap(...VIEW_MENU);
        await sleep(500);
        await tap(...VIEW_3D);
        await move(...MIDDLE, 400);
        await sleep(2500);
        await drag(MIDDLE[0], MIDDLE[1], MIDDLE[0] + 70, MIDDLE[1] + 6, "left", 2000);
        await check("threed-turned");
        await drag(MIDDLE[0] + 70, MIDDLE[1] + 6, MIDDLE[0] + 20, MIDDLE[1] + 2, "left", 1400);
        await before(until);
    });
    await check("threed");
    await say("doors", async () => {
        const until = said("doors");
        await tap(...DOORS);
        await move(MIDDLE[0], MIDDLE[1] + 40, 400);
        await drag(MIDDLE[0], MIDDLE[1] + 40, MIDDLE[0] - 50, MIDDLE[1] + 40, "left", 2300);
        await check("doors-closed");
        await before(until, 2500);
        await tap(...DOORS);
        await move(MIDDLE[0], MIDDLE[1] + 40, 400);
        await drag(MIDDLE[0] - 50, MIDDLE[1] + 40, MIDDLE[0] - 20, MIDDLE[1] + 40, "left", 1200);
        await before(until);
    });
    await check("doors");
    await say("wires", async () => {
        const until = said("wires");
        await zoomAt(650, 330, 9, 8);
        await check("wires-near");
        await drag(650, 420, 680, 423, "left", 2200);
        await move(660, 300, 600);
        await before(until, 1500);
        await zoomAt(650, 330, -9, 8);
        await before(until);
    });
    await check("wires");
    await say("properties", async () => {
        const until = said("properties");
        await point(window, [[1150, 258, 2], [1150, 360, 2], [1160, 463, 1], [1160, 489, 2], [1160, 540, 3], [1120, 662, 4], [1140, 688, 4]], until);
    });
    await check("properties");
    await say("reports", async () => {
        const until = said("reports"), length = lengths.reports * 1000;
        await workspace(SCHEMATIC, 1200);
        await scroll(140, 450, 400);
        if (mode === "check") await check("navigator");
        await report(PAGE[6.8], true);
        await before(until, length * 0.68);
        if (mode === "check") await check("duct-fill");
        await report(PAGE[6.9]);
        await move(700, 290, 500);
        await before(until, length * 0.3);
        if (mode === "check") await check("climate");
        await report(PAGE[6.11]);
        await move(930, 330, 600);
        await before(until);
    });
    await check("routing");
    await say("mounting", async () => {
        const until = said("mounting");
        await tap(...PAGE[7.1]);
        await sleep(500);
        await fit();
        const view = near(FIT, FIT(150, 120), 8);
        await zoomAt(...FIT(150, 120), 8);
        await point(view, [[110, 90, 3], [160, 90, 2], [185, 90, 1], [220, 90, 1], [260, 72, 1], [310, 72, 1], [396, 35, 3]], until);
    });
    await check("mounting");
    await say("outro", async () => {
        await sleep(800);
        await fit();
        await move(820, 600, 800);
    });
    await check("end");
}
