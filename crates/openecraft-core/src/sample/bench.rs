//! Benchmark projects of the speed budgets (`docs/architecture.md`, `benches/speed.rs`,
//! `benches/frame.rs`): a plant of any number of pages and a page with 100,000 entities,
//! generated the same way for the same seed.

use super::*;

/// Pages of the two benchmark projects.
pub const BENCH_SIZES: [usize; 2] = [1_000, 5_000];
/// The seed the benchmarks build their projects with, so that their numbers compare.
pub const BENCH_SEED: u64 = 2026;

/// Reports among the pages: one every this many pages.
const REPORT_EVERY: usize = 50;

/// Small linear congruential generator: the benchmark must not depend on a crate or the machine.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// A project of `pages` pages: a cover sheet, a report every [`REPORT_EVERY`] pages and
/// schematic pages in between, each with a fuse, two or three push button / contactor /
/// lamp branches, a PLC input and output and, on every fourth, a terminal and a cable.
/// All tags are unique; `seed` varies the number of branches.
pub fn bench_project(pages: usize, seed: u64) -> Project {
    bench(pages, seed, false)
}

/// [`bench_project`] with structure in the tags: a plant `=P1`, `=P2`, … of 100 pages each with a
/// cabinet `+C1`, `+C2`, … of 25 pages each (`=P1+C2-K31`), and every tenth fuse listed under a
/// further designation (`=S3-F40`): what the views of the devices by structure group (roadmap 2.41).
pub fn structured_bench_project(pages: usize, seed: u64) -> Project {
    bench(pages, seed, true)
}

fn bench(pages: usize, seed: u64, structured: bool) -> Project {
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    prj.info = ProjectInfo { name: format!("Benchmark {pages} pages"), company: "OpenECraft".into(), creator: "OpenECraft".into(), date: "2026-11-30".into(), revision: "A".into(), ..Default::default() };
    prj.apply_preset(crate::potentials::Preset::Iec60204);
    prj.wire_colors = true;
    let db = PartsDb::default();
    let mut rng = Rng(seed);
    let mut parts: Vec<(String, &'static str)> = Vec::new();
    let mut cables = Vec::new();
    let mut further = Vec::new();
    add_page(&mut prj, "1", "Cover sheet", PageKind::Cover);
    for n in 2..=pages {
        let name = n.to_string();
        if n % REPORT_EVERY == 0 {
            let kind = [ReportKind::DeviceList, ReportKind::BillOfMaterials, ReportKind::CableOverview][n / REPORT_EVERY % 3];
            add_page(&mut prj, &name, "Report", PageKind::Report(kind.into()));
            continue;
        }
        let page = add_page(&mut prj, &name, &format!("Feeder {n}"), PageKind::Schematic);
        let st = if structured { format!("=P{}+C{}", n / 100 + 1, n / 25 + 1) } else { String::new() };
        let mut g = Pg { prj: &mut prj, page };
        g.sym("pot_24", 20.0, 24.0, 3, "", "+24V", "").w(24.0, 24.0, 400.0, 24.0);
        g.sym("pot_0v", 20.0, 236.0, 3, "", "0V", "").w(24.0, 236.0, 400.0, 236.0);
        let fuse = format!("{st}-F{n}");
        if structured && n % 10 == 0 {
            further.push((fuse.clone(), format!("=S{}-F{n}", n % 7)));
        }
        g.sym("cb1", 60.0, 48.0, 0, &fuse, "", "Control voltage").w(60.0, 24.0, 60.0, 44.0);
        parts.push((fuse, "GEN.MCB-1P-C6"));
        let branches = 2 + rng.below(2) as usize;
        let mut bus = vec![(60.0, 52.0), (60.0, 64.0)];
        for j in 0..branches {
            let x = 60.0 + 80.0 * j as f32;
            let (sw, k, lamp) = (format!("{st}-S{n}{j}"), format!("{st}-K{n}{j}"), format!("{st}-P{n}{j}"));
            bus.extend([(x, 64.0), (x + 40.0, 64.0)]);
            g.sym("pb_no", x, 100.0, 0, &sw, "", "Start").w(x, 64.0, x, 96.0);
            g.sym("coil", x, 150.0, 0, &k, "", "Contactor").w(x, 104.0, x, 146.0).w(x, 154.0, x, 236.0);
            g.sym("no", x + 40.0, 100.0, 0, &k, "", "").pins(&["13", "14"]).w(x + 40.0, 64.0, x + 40.0, 96.0);
            g.sym("lamp", x + 40.0, 180.0, 0, &lamp, "", "Running").w(x + 40.0, 104.0, x + 40.0, 176.0).w(x + 40.0, 184.0, x + 40.0, 236.0);
            parts.extend([(sw, "GEN.PB-GN-1NO"), (k, "GEN.CT-9A-24DC"), (lamp, "GEN.LMP-GN-24")]);
        }
        g.path(&bus);
        let (prox, input, output, valve) = (format!("{st}-B{n}"), format!("{st}-A{n}"), format!("{st}-U{n}"), format!("{st}-Y{n}"));
        g.sym("prox", 330.0, 60.0, 0, &prox, "", "Part present").w(330.0, 24.0, 330.0, 56.0).w(330.0, 64.0, 330.0, 80.0);
        g.sym("plc_in", 330.0, 84.0, 0, &input, &format!("I{}.{}", n / 8, n % 8), "Part present");
        g.sym("plc_out", 370.0, 120.0, 0, &output, &format!("Q{}.{}", n / 8, n % 8), "Valve").w(370.0, 124.0, 370.0, 156.0);
        g.sym("valve", 370.0, 160.0, 0, &valve, "", "Valve").w(370.0, 164.0, 370.0, 236.0);
        parts.extend([(prox, "GEN.PROX-M12-PNP"), (input, "GEN.PLC-DI16"), (output, "GEN.PLC-DO16"), (valve, "GEN.SV-24DC")]);
        if n % 4 == 0 {
            let (strip, cable, load) = (format!("{st}-X{n}"), format!("-W{n}"), format!("{st}-P{n}9"));
            g.sym("term", 260.0, 100.0, 0, &strip, "1", "").w(260.0, 24.0, 260.0, 96.0);
            g.sym("lamp", 260.0, 180.0, 0, &load, "", "Remote").w(260.0, 184.0, 260.0, 236.0);
            g.w(260.0, 104.0, 260.0, 176.0);
            parts.extend([(strip, "GEN.TB-2.5"), (load, "GEN.LMP-GN-24")]);
            cables.push((page, cable));
        }
    }
    for (tag, part) in &parts {
        prj.devices.insert(tag.clone(), DeviceData { parts: vec![PartRef { number: part.to_string(), count: 1, total: false, ..Default::default() }], ..Default::default() });
    }
    for (tag, designation) in further {
        prj.devices.entry(tag).or_default().values.insert(crate::structure::FURTHER_DESIGNATIONS.into(), designation);
    }
    let mut used: Vec<&str> = parts.iter().map(|p| p.1).collect();
    used.sort_unstable();
    used.dedup();
    for part in used.into_iter().chain(["GEN.CBL-4G1.5"]) {
        crate::parts::ensure_in_project(&mut prj, &db, part);
    }
    let part = db.get("GEN.CBL-4G1.5").expect("cable part");
    for (page, tag) in cables {
        let id = prj.new_id();
        prj.cables.push(Cable {
            id,
            tag: tag.clone(),
            cable_type: part.type_number.clone(),
            cores: part.tech_value("Cores").unwrap_or_default().into(),
            cross_section: part.tech_value("Cross-section").unwrap_or_default().into(),
            length: 2.0,
            part: part.number.clone(),
            ..Default::default()
        });
        let wires = prj.pages[page].wires.iter().filter(|w| w.a == p(260.0, 104.0) && w.b == p(260.0, 176.0)).map(|w| w.id).collect();
        let cores = crate::ops::cores_for(&mut prj, page, &wires, &tag);
        crate::line::put_cores(&mut prj, &cores);
    }
    number_wires(&mut prj);
    crate::line::migrate(&mut prj);
    prj
}

/// The demo project with its schematic pages copied until it has at least `pages` pages (whole
/// copies of all of them); every copy gets new ids and device tags of its own (`=C1-K1`, not
/// placed in the panel). The benchmark projects of the speed budgets (roadmap 1.1) and of the
/// `scale` example of `openecraft-api`, the reference by decision 0.12.
pub fn scale_project(pages: usize) -> Project {
    let mut prj = demo_project();
    let templates: Vec<_> = prj.pages.iter().filter(|p| p.kind == PageKind::Schematic).cloned().collect();
    let mut n = 0;
    while prj.pages.len() < pages {
        n += 1;
        for t in &templates {
            let mut p = t.clone();
            p.id = prj.new_id();
            p.name = format!("{}.{n}", t.name);
            p.function = format!("C{n}");
            for s in &mut p.symbols {
                s.id = prj.new_id();
                if s.tag.starts_with('-') {
                    s.set_tag(format!("=C{n}{}", s.tag));
                }
            }
            for w in &mut p.wires {
                w.id = prj.new_id();
            }
            prj.pages.push(p);
        }
    }
    prj.normalize();
    prj
}

/// Entities of the page of [`big_page_project`]: symbols, wires, texts and the elements of
/// its reference drawing.
pub const BIG_PAGE_ENTITIES: usize = 100_000;

/// Cells of the big page in each direction; each cell holds a symbol, five wires, two
/// texts and two elements of the reference drawing.
const BIG_CELLS: usize = 100;

/// A project of one A0 schematic page with [`BIG_PAGE_ENTITIES`] entities (the 60 fps
/// budget of `docs/architecture/speed.md`): 10,000 tagged symbols, 50,000 wires, 20,000
/// texts and a reference drawing of 20,000 lines and circles on a black layer, in a grid
/// of [`BIG_CELLS`] × [`BIG_CELLS`] cells. `seed` varies the symbols.
pub fn big_page_project(seed: u64) -> Project {
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    prj.info = ProjectInfo { name: "Benchmark page of 100,000 entities".into(), company: "OpenECraft".into(), creator: "OpenECraft".into(), date: "2026-12-07".into(), revision: "A".into(), ..Default::default() };
    prj.apply_preset(crate::potentials::Preset::Iec60204);
    let page = add_page(&mut prj, "1", "Dense page", PageKind::Schematic);
    prj.pages[page].frame = "A0 landscape".into();
    let mut rng = Rng(seed);
    let (dx, dy, x0, y0) = (11.2, 8.0, 30.0, 20.0);
    // The reference drawing as DXF `code value` pairs.
    let mut dxf = vec!["0 SECTION", "2 HEADER", "9 $INSUNITS", "70 4", "0 ENDSEC", "0 SECTION", "2 TABLES", "0 TABLE", "2 LAYER", "0 LAYER", "2 PLAN", "70 0", "62 7", "0 ENDTAB", "0 ENDSEC", "0 SECTION", "2 ENTITIES"].into_iter().map(String::from).collect::<Vec<_>>();
    let mut g = Pg { prj: &mut prj, page };
    for row in 0..BIG_CELLS {
        for col in 0..BIG_CELLS {
            let (x, y) = (x0 + dx * col as f32, y0 + dy * row as f32);
            let n = row * BIG_CELLS + col;
            let key = ["coil", "no", "lamp", "pb_no"][rng.below(4) as usize];
            g.sym(key, x + 4.0, y + 4.0, 0, &format!("-K{n}"), "", "");
            g.path(&[(x, y), (x + 4.0, y), (x + 4.0, y + 1.0)]).path(&[(x + 4.0, y + 7.0), (x + 4.0, y + 8.0), (x + 8.0, y + 8.0)]).w(x + 8.0, y, x + 8.0, y + 6.0);
            g.text(x + 6.0, y + 2.0, &format!("N{n}"), 1.2).text(x + 6.0, y + 6.0, &format!("{row}.{col}"), 1.0);
            let (px, py) = (x - 20.0, 790.0 - y);
            dxf.extend(["0 LINE".into(), "8 PLAN".into(), format!("10 {px}"), format!("20 {py}"), format!("11 {}", px + dx), format!("21 {py}")]);
            dxf.extend(["0 CIRCLE".into(), "8 PLAN".into(), format!("10 {}", px + 9.0), format!("20 {}", py - 4.0), "40 1.5".into()]);
        }
    }
    dxf.extend(["0 ENDSEC".into(), "0 EOF".into()]);
    let dxf: Vec<&str> = dxf.iter().flat_map(|pair| pair.splitn(2, ' ')).collect();
    let mut r = RefDrawing { id: prj.new_id(), name: "Floor plan".into(), at: p(20.0, 810.0), fade: 60, ..Default::default() };
    crate::ref_drawing::load(&mut r, "floor plan.dxf", &dxf.join("\n")).expect("the generated drawing reads");
    prj.pages[page].graphics_mut().ref_drawings_mut().push(r);
    prj
}

/// Pages of the project of [`layout_bench_project`]: the large panel layout of the 3D view
/// benchmark (roadmap 1.18).
pub const LAYOUT_BENCH_PAGES: usize = 500;

/// Enclosures of the panel layout of [`layout_bench_project`]: their part, the width of their
/// mounting plate inside the duct frame, the heights of the rails and of the ducts between them.
const LAYOUT_CABINET: &str = "GEN.TS-1200X2000X600";
const LAYOUT_PLATE: f32 = 1150.0;
const LAYOUT_RAILS: [f32; 6] = [300.0, 560.0, 820.0, 1080.0, 1340.0, 1600.0];
const LAYOUT_DUCTS: [f32; 7] = [170.0, 430.0, 690.0, 950.0, 1210.0, 1470.0, 1730.0];
/// Enclosures bayed side by side to a line-up.
const LAYOUT_LINEUP: usize = 5;

/// [`bench_project`] of `pages` pages with a panel layout: all of its devices side by side on
/// the rails of enclosures of 1200 × 2000 mm with a duct frame and ducts between the rails,
/// in the order of the pages (so that the wires of a page stay in one enclosure), a new
/// enclosure where one is full, five of them bayed to a line-up. The large panel layout of
/// the 3D view benchmark (`benches/view3d.rs` of `openecraft-canvas`, roadmap 1.18).
pub fn layout_bench_project(pages: usize, seed: u64) -> Project {
    let mut prj = bench_project(pages, seed);
    prj.info.name = format!("Benchmark panel layout of {pages} pages");
    let db = PartsDb::default();
    for part in [LAYOUT_CABINET, crate::panel::RAIL_PART, crate::panel::DUCT_PART] {
        crate::parts::ensure_in_project(&mut prj, &db, part);
    }
    let mut tags: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for sym in prj.pages.iter().flat_map(|pg| &pg.symbols) {
        if prj.devices.contains_key(&sym.tag) && seen.insert(sym.tag.clone()) {
            tags.push(sym.tag.clone());
        }
    }
    let mut enc: Option<usize> = None;
    let (mut rail, mut x) = (LAYOUT_RAILS.len(), 0.0);
    for tag in &tags {
        let (w, h) = crate::panel::device_size(&prj, tag).map_or((40.0, 40.0), |d| (d.w, d.h));
        if x + w > LAYOUT_PLATE - 60.0 {
            (rail, x) = (rail + 1, 70.0);
        }
        if enc.is_none() || rail >= LAYOUT_RAILS.len() {
            let n = prj.layout.enclosures.len();
            let e = super::cabinets::enclosure(&mut prj, LAYOUT_CABINET, &format!("+L{}", n + 1));
            super::cabinets::ducts_and_rails(&mut prj, e, LAYOUT_PLATE, &LAYOUT_RAILS, &LAYOUT_DUCTS);
            if !n.is_multiple_of(LAYOUT_LINEUP) {
                prj.layout.enclosures[e].bayed_to = prj.layout.enclosures[e - 1].id;
            }
            (enc, rail, x) = (Some(e), 0, 70.0);
        }
        let e = enc.expect("an enclosure");
        crate::panel::place_device(&mut prj, e, tag, p(x, LAYOUT_RAILS[rail] - h / 2.0));
        x += crate::panel::snap(w + 10.0);
    }
    prj
}

#[cfg(test)]
mod tests;
