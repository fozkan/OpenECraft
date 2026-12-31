// What the videos that walk through an example project share (video-star-delta.mjs,
// video-conveyor.mjs): the places of the window they click at, the views of a page
// they look at with Ctrl and the mouse wheel, and a pointer that keeps time with the
// text of its step.

// The pixel of a point of a page in mm when the page is fitted (View > Fit page): in
// the Schematic workspace and in the Simulation workspace without its Timing diagram.
export const FIT = (x, y) => [276.2 + x * 1.583, 209.6 + y * 1.583];
export const SIM = (x, y) => [260.0 + x * 1.583, 209.7 + y * 1.583];
// What a step of Ctrl and the wheel enlarges by, and the view after `steps` of them
// at the pixel `at` of the view `from`.
const STEP = 1.0509;
export const near = (from, at, steps) => (x, y) => {
    const [px, py] = from(x, y), k = STEP ** steps;
    return [at[0] + (px - at[0]) * k, at[1] + (py - at[1]) * k];
};
// The ribbon: the row of its tabs, the tabs View and Tools and the one of the
// Simulation workspace, Fit page of the View tab and Simulation of the Tools tab.
export const [TAB_Y, VIEW, TOOLS, SIMULATION_TAB, FIT_PAGE, SIMULATION] = [37, 211, 499, 755, [34, 75], [177, 75]];
// The ribbon of the Simulation workspace: Pause, Reset, Simulation speed with its
// entry 1/2, the Timing diagram.
export const [PAUSE, RESET, SPEED, HALF, TIMING] = [[104, 65], [104, 109], [232, 65], [178, 117], [388, 87]];
// The workspaces of the title bar.
export const [WORKSPACE, SCHEMATIC, PANEL, SIMULATE] = [[333, 12], [318, 40], [324, 65], [319, 190]];
// The panes at the right of the Simulation workspace.
export const [CONTROL_PANE, PROGRAM_PANE] = [[1046, 159], [1168, 159]];
// Where a report page has its table, as the view of a fitted page.
export const REPORT = [409, 282];
// The colours of the simulation: live, the return path, working, actuated.
export const [RED, BLUE, ORANGE, GREEN] = [[214, 48, 49], [38, 110, 214], [232, 150, 0], [30, 150, 70]];

// The welcome page of 0.1.8 is a tab with the examples as a list of links: the wheel
// brings its end into the pane, where the links stand at the same place whatever is
// above them.
const LINK = level => [430, 390 - 24 * (19 - level) + BACK];
const BACK = 240;
export async function openExample({ scroll, click, sleep, shot, mode }, level, wait = 4500) {
    await scroll(650, 450, 2400, 60);
    await scroll(650, 450, -BACK, 12);
    if (mode === "check") await shot("check-examples");
    await click(...LINK(level), 300);
    await sleep(wait);
}

// A row of the pane Layout spaces, counted from its first.
export const ROW = n => [90, 222 + 26 * n];
// An example in the 3D view of the Panel layout workspace, without the Messages pane
// (the panes of a workspace are its own): for the Shorts that turn a cabinet, a room or
// a site. `row` is what the view shows, when it is not the first enclosure, `show` the
// entries of the menu Show to click then (WHOLE_BUILDING, ...). The workspace menu
// stands behind the name of the page: this place is in it with a long name and with a
// short one.
export const [WHOLE_BUILDING, NO_WALLS_IN_FRONT, NO_CEILING] = [329, 353, 377];
export async function threeD(api, level, row = null, show = []) {
    const { click, drag, sleep } = api;
    await openExample(api, level, 7000);
    await click(390, 12, 250);
    await sleep(700);
    await click(390, 65, 250);
    await sleep(4000);
    await click(997, 597, 250);
    await sleep(600);
    await click(1032, 546, 250);
    await sleep(800);
    if (row) {
        await click(...row, 250);
        await sleep(1500);
    }
    await click(930, 75, 250);
    await sleep(600);
    await click(934, 137, 250);
    await sleep(10000);
    for (const entry of show) {
        await click(1001, 75, 250);
        await sleep(700);
        await click(1030, entry, 250);
        await sleep(2500);
    }
    // The view draws what it shows now only once it is moved.
    await drag(600, 560, 612, 562);
    await sleep(1500);
}

// The helpers of a video, from what record.mjs gives its steps.
export function walk(api) {
    const { click, move, sleep, count, log, lengths } = api;
    const tap = (x, y) => click(x, y, 200);
    async function fit() {
        await tap(VIEW, TAB_Y);
        await sleep(200);
        await tap(...FIT_PAGE);
        await sleep(400);
    }
    async function workspace(entry, wait = 1500) {
        await tap(...WORKSPACE);
        await sleep(500);
        await tap(...entry);
        await sleep(wait);
    }
    // When the text of a step that begins now is said.
    const said = name => Date.now() + lengths[name] * 1000 - 200;
    // Waits until `ms` before `until`, a moment at least.
    const before = (until, ms = 0) => sleep(Math.max(300, until - ms - Date.now()));
    // The pointer shows the places of a view one after the other and is done at
    // `until`: the third number of a place is the share of the time it rests there.
    async function point(view, places, until) {
        let each = 700;
        for (const [i, [x, y, share = 1]] of places.entries()) {
            const began = Date.now();
            await move(...view(x, y), 350);
            each = Date.now() - began;
            const left = until - Date.now() - each * (places.length - 1 - i);
            const rest = places.slice(i).reduce((sum, p) => sum + (p[2] ?? 1), 0);
            await sleep(Math.max(150, left * share / rest));
        }
    }
    // Waits until the window shows a colour around a place (a coil that picks up, an
    // input that turns on), `ms` at most, and logs how long that took: the time of
    // the simulation is not the one of the video.
    async function shows(name, [x, y], rgb, ms = 20000) {
        const began = Date.now();
        while (Date.now() - began < ms && await count(x - 9, y - 9, 18, 18, rgb) < 3) await sleep(80);
        log(`    ${name} after ${((Date.now() - began) / 1000).toFixed(1)} s`);
    }
    // Before the camera starts: the Simulation workspace without its Timing diagram,
    // so that the page has the room; then the start page again.
    async function setup() {
        await tap(45, 83);
        await sleep(800);
        await workspace(SIMULATE, 2500);
        await tap(308, 570);
        await sleep(800);
        await workspace(SCHEMATIC);
        await tap(24, TAB_Y);
        await sleep(800);
        await move(640, 420, 300);
    }
    return { tap, fit, workspace, said, before, point, shows, setup };
}
