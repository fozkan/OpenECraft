//! What declared reads cost and save on the benchmark project (roadmap 2.4, `docs/roadmap/plans/2-4-incremental-queries.md`):
//! the areas copied and compared, the checks run first and after an edit of what they do not read, and each report asked
//! for the first time and again after such an edit.
//!
//!     cargo bench -p openecraft-analysis --bench reads               # 2,000 pages
//!     cargo bench -p openecraft-analysis --bench reads -- 1000       # another size
//!
//! No benchmark crate and no limits.

use openecraft_api::Plugins;
use openecraft_core::analysis::QueryDb;
use openecraft_core::model::ReportId;
use openecraft_core::report_queries::Area;
use openecraft_core::ext::Reads;
use openecraft_core::sample::bench_project;
use std::time::Instant;

const SEED: u64 = 2026;

fn main() {
    let pages: usize = std::env::args().skip(1).find_map(|a| a.parse().ok()).unwrap_or(2000);
    let prj = bench_project(pages, SEED);
    let plugins = Plugins::new(Vec::<String>::new());
    areas(&prj, pages);
    declared_checks(&plugins, &prj, pages);
    declared(&plugins, prj, pages);
}

/// Each area of the analysis a declared check can read, alone: its copy taken by the first analysis, then compared
/// with the next one after an edit of what it does not hold (the project info).
fn areas(prj: &openecraft_core::model::Project, pages: usize) {
    let mut cache = QueryDb::default();
    let mut prj = prj.clone();
    let first = cache.analyse(&prj);
    prj.info.name.push('x');
    let second = cache.analyse(&prj);
    for area in [Area::Pages, Area::Netlist, Area::Open, Area::Connections, Area::Index, Area::Ends] {
        let check = openecraft_core::ext::Check::reading("area", "Area", &[area], |_| Ok(Vec::new()));
        let mut checks = openecraft_core::ext::CheckQueries::default();
        let at = Instant::now();
        checks.prepare([&check], &prj, &first);
        let copied = at.elapsed().as_secs_f64() * 1000.0;
        let at = Instant::now();
        checks.prepare([&check], &prj, &second);
        let compared = at.elapsed().as_secs_f64() * 1000.0;
        println!("area {area:?} on {pages} pages: copied {copied:.1} ms, compared after an unrelated edit {compared:.3} ms");
    }
}

/// The checks that declare their reads: all of them run through the queries the first time, then again after an
/// edit of what they do not read (the project info): the areas they read compared with the copies, then the issues
/// kept.
fn declared_checks(plugins: &Plugins, prj: &openecraft_core::model::Project, pages: usize) {
    let checks: Vec<&openecraft_core::ext::Check> = plugins.checks().filter(|c| matches!(&c.reads, Reads::Declared(d) if !d.areas.is_empty())).collect();
    let mut cache = QueryDb::default();
    let mut prj = prj.clone();
    let an = cache.analyse(&prj);
    let at = Instant::now();
    openecraft_api::run_checks_in(cache.checks_mut(), checks.iter().copied(), &prj, &an);
    let cold = at.elapsed().as_secs_f64() * 1000.0;
    prj.info.name.push('x');
    let an = cache.analyse(&prj);
    let at = Instant::now();
    cache.checks_mut().prepare(checks.iter().copied(), &prj, &an);
    let compared = at.elapsed().as_secs_f64() * 1000.0;
    let at = Instant::now();
    openecraft_api::run_checks_in(cache.checks_mut(), checks.iter().copied(), &prj, &an);
    let kept = at.elapsed().as_secs_f64() * 1000.0;
    let names: Vec<&str> = checks.iter().map(|c| c.name.as_str()).collect();
    println!("# declared checks on {pages} pages ({}): first {cold:.1} ms, after an unrelated edit {compared:.1} ms to compare what they read and {kept:.1} ms to keep their issues", names.join(", "));
}

/// The reports that declare their reads: the table asked for the first time, then after an edit of what they do
/// not read (the revisions; the device list reads the project info) and an analysis of the project. The second is
/// the same table, kept.
fn declared(plugins: &Plugins, mut prj: openecraft_core::model::Project, pages: usize) {
    let mut cache = QueryDb::default();
    let names: Vec<String> = plugins.reports().filter(|r| r.reads.is_some() && r.areas.contains(&Area::Pages)).map(|r| r.name.clone()).collect();
    let analyse = |cache: &mut QueryDb, prj: &openecraft_core::model::Project| {
        let mut an = cache.analyse(prj);
        an.set_reports(plugins.reports().cloned());
        an
    };
    let timed = |an: &openecraft_core::analysis::Analysis, prj: &openecraft_core::model::Project, name: &str| {
        let at = Instant::now();
        let table = an.report(prj, ReportId::new(name)).expect("report");
        (at.elapsed().as_secs_f64() * 1000.0, table)
    };
    let first = analyse(&mut cache, &prj);
    let cold: Vec<_> = names.iter().map(|n| timed(&first, &prj, n)).collect();
    prj.revisions.push(Default::default());
    let second = analyse(&mut cache, &prj);
    for (name, (cold_ms, table)) in names.iter().zip(&cold) {
        let (kept_ms, again) = timed(&second, &prj, name);
        println!("declared {name} first {cold_ms:.1} kept after an unrelated edit {kept_ms:.1} same table {}", std::sync::Arc::ptr_eq(table, &again));
    }
    println!("# declared reports on {pages} pages: first {:.1} ms in all, {} computed", cold.iter().map(|c| c.0).sum::<f64>(), second.reports_computed());
}
