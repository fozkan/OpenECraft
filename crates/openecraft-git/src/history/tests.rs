use super::*;
use crate::git;
use crate::testing::Repo;
use openecraft_base::timing;
use std::time::{Duration, Instant};

const ENTRY: &str = "plant.oecproj";
const SEGMENT: &str = "1/2026-12-03-a1b2.jsonl";

impl Repo {
    /// Appends `lines` to the segment of the project in the folder `place`.
    fn append(&self, place: &str, segment: &str, lines: &[&str]) {
        let file = self.0.join(place).join(DIR).join(segment);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let old = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::write(&file, old + &lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    }
}

/// The origins of `lines` of the segment of the project in `dir`: the title of the commit, `~` before one that may not be
/// the first, `-` for none and `?` for not known.
fn titles(dir: &Path, segment: &str, lines: &[&str]) -> Vec<String> {
    let title = |origin: Origin| match origin {
        Origin::Commit(commit) => commit.title.clone(),
        Origin::UpTo(commit) => format!("~{}", commit.title),
        Origin::NoCommit => "-".into(),
        Origin::Unknown => "?".into(),
    };
    found(dir, segment, lines).into_iter().map(title).collect()
}

fn found(dir: &Path, segment: &str, lines: &[&str]) -> Vec<Origin> {
    let wanted: Vec<Wanted> = lines.iter().map(|line| (segment.to_string(), line_key(line.as_bytes()))).collect();
    let mut found = vec![None; lines.len()];
    origins(dir, ENTRY, &wanted, &mut |part| part.into_iter().for_each(|(at, origin)| assert!(found[at].replace(origin).is_none(), "once")), &|| false).unwrap();
    found.into_iter().map(|origin| origin.expect("each line is told")).collect()
}

#[test]
fn a_line_is_of_the_first_commit_that_has_it_through_a_merge_and_a_move() {
    let Some(repo) = Repo::new("origins") else { return };
    let old = "a plant";
    repo.append(old, SEGMENT, &["one"]);
    assert_eq!(titles(&repo.folder(), SEGMENT, &["one"]), ["-"], "before the first commit");
    repo.commit("first");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.append(old, SEGMENT, &["two"]);
    repo.commit("on the side");
    repo.append(old, SEGMENT, &["three"]);
    repo.commit("later on the side");
    repo.git(&["checkout", "-q", "start"]);
    std::fs::create_dir_all(repo.0.join("new")).unwrap();
    repo.git(&["mv", old, "new/plant"]);
    repo.append("new/plant", "2/2026-12-04-c3d4.jsonl", &["other client"]);
    repo.commit("moved");
    repo.git(&["merge", "-q", "--no-commit", "side"]);
    // A line only the merge itself brings.
    let new = repo.0.join("new/plant");
    repo.append("new/plant", SEGMENT, &["four"]);
    let under_way = titles(&new, SEGMENT, &["one", "two", "four"]);
    assert_eq!(under_way, ["first", "on the side", "-"], "the merge is under way");
    repo.commit("merge");
    repo.append("new/plant", SEGMENT, &["five"]);
    let told = found(&new, SEGMENT, &["one", "two", "three", "four", "five"]);
    assert_eq!(titles(&new, SEGMENT, &["one", "two", "three", "four", "five"]), ["first", "on the side", "later on the side", "merge", "-"]);
    assert_eq!(titles(&new, "2/2026-12-04-c3d4.jsonl", &["other client"]), ["moved"]);
    let [Origin::Commit(first), Origin::Commit(side), _, Origin::Commit(merge), _] = &told[..] else { panic!("{told:?}") };
    assert!(first.before.is_none() && !first.cut, "a commit without a parent");
    assert_eq!(side.before.as_deref(), Some(first.id.as_str()));
    // Of the two sides of a merge the one it was made on.
    assert_eq!(repo.git(&["rev-parse", "--short=10", "HEAD^1"]), *merge.before.as_ref().unwrap());
    assert!(first.day.len() == 10 && repo.git(&["rev-list", "--max-parents=0", "HEAD"]).starts_with(&first.id));
}

/// The folder has another name than in the last commit, and before that one it had a third; a copy beside it was in none.
#[test]
fn a_move_that_is_not_committed_keeps_the_commits() {
    let Some(repo) = Repo::new("origins-moving") else { return };
    repo.write(ENTRY, r#"{"id":"0123456789abcdef"}"#);
    repo.append("a plant", SEGMENT, &["one"]);
    repo.commit("first");
    repo.git(&["mv", "a plant", "b plant"]);
    repo.commit("moved");
    repo.append("b plant", SEGMENT, &["two"]);
    repo.commit("second");
    let to = repo.0.join("deeper/c plant");
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::rename(repo.0.join("b plant"), &to).unwrap();
    repo.append("deeper/c plant", SEGMENT, &["three"]);
    assert_eq!(titles(&to, SEGMENT, &["one", "two", "three"]), ["first", "second", "-"]);
    // Staged, it is in no commit either.
    repo.git(&["add", "-A"]);
    assert_eq!(titles(&to, SEGMENT, &["one", "two", "three"]), ["first", "second", "-"]);
    repo.git(&["checkout", "HEAD", "--", "b plant"]);
    assert_eq!(titles(&to, SEGMENT, &["one", "two", "three"]), ["-", "-", "-"], "the original is there");
}

/// The lines of a copy came with the commit of the copy: the project was not in the ones before.
#[test]
fn a_copy_of_a_project_starts_with_its_own_commit() {
    let Some(repo) = Repo::new("origins-copy") else { return };
    repo.append("a plant", SEGMENT, &["one"]);
    repo.commit("first");
    repo.append("copy", SEGMENT, &["one"]);
    repo.commit("copied");
    assert_eq!(titles(&repo.0.join("copy"), SEGMENT, &["one"]), ["copied"]);
    assert_eq!(titles(&repo.folder(), SEGMENT, &["one"]), ["first"]);
}

#[test]
fn a_folder_whose_name_starts_with_a_space_has_its_commits() {
    let Some(repo) = Repo::new("origins-space") else { return };
    repo.append(" plant", SEGMENT, &["one"]);
    repo.commit("first");
    assert_eq!(titles(&repo.0.join(" plant"), SEGMENT, &["one"]), ["first"]);
}

#[test]
fn a_segment_rewritten_or_removed_is_read_as_each_commit_has_it() {
    let Some(repo) = Repo::new("origins-rewritten") else { return };
    let file = repo.folder().join(DIR).join(SEGMENT);
    repo.append("a plant", SEGMENT, &["one", "two"]);
    repo.commit("first");
    std::fs::write(&file, "one\r\nTWO\r\n").unwrap();
    repo.commit("rewritten");
    std::fs::remove_file(&file).unwrap();
    repo.commit("removed");
    repo.append("a plant", SEGMENT, &["one", "TWO", "three"]);
    repo.commit("back");
    assert_eq!(titles(&repo.folder(), SEGMENT, &["one", "two", "TWO", "three"]), ["first", "first", "rewritten", "back"]);
    // A segment no commit has.
    assert_eq!(titles(&repo.folder(), "1/2026-12-09-ffff.jsonl", &["one"]), ["-"]);
}

#[test]
fn a_clone_without_all_commits_says_what_it_cannot_tell() {
    let Some(repo) = Repo::new("origins-clone") else { return };
    for line in ["one", "two", "three"] {
        repo.append("a plant", SEGMENT, &[line]);
        repo.commit(line);
    }
    let from = format!("file:///{}", repo.0.display().to_string().replace('\\', "/").trim_start_matches('/'));
    repo.git(&["config", "uploadpack.allowFilter", "true"]);
    let clone = |name: &str, how: &str| {
        let to = repo.0.join(".git").join(name);
        repo.git(&["clone", "-q", how, &from, &to.display().to_string()]);
        // Nothing can be fetched from here on.
        git(&to, &["remote", "set-url", "origin", "nowhere"], None).unwrap();
        to.join("a plant")
    };
    let shallow = clone("shallow-clone", "--depth=2");
    assert_eq!(titles(&shallow, SEGMENT, &["one", "two", "three"]), ["~two", "~two", "three"]);
    let Origin::UpTo(commit) = &found(&shallow, SEGMENT, &["one"])[0] else { panic!("cut off") };
    assert!(commit.cut && commit.before.is_none());

    let partial = clone("partial-clone", "--filter=blob:none");
    let lacks = || String::from_utf8(git(&partial, &["rev-list", "--objects", "--missing=print", "HEAD"], None).unwrap()).unwrap().lines().filter(|l| l.starts_with('?')).count();
    let before = lacks();
    assert!(before > 0, "the clone lacks files");
    assert_eq!(titles(&partial, SEGMENT, &["one", "three", "four"]), ["~three", "~three", "?"]);
    assert_eq!(lacks(), before);
}

/// A segment kept in another form by a filter tells nothing about its lines.
#[test]
fn a_pointer_of_git_lfs_is_no_segment() {
    let Some(repo) = Repo::new("origins-lfs") else { return };
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 4", "0".repeat(64));
    repo.append("a plant", SEGMENT, &[&pointer]);
    repo.commit("a pointer");
    assert_eq!(titles(&repo.folder(), SEGMENT, &["one"]), ["?"]);
}

/// Neither the programs the settings of a repository name nor its other settings of `git log` count.
#[test]
fn no_setting_of_the_repository_changes_the_answer() {
    let Some(repo) = Repo::new("origins-settings") else { return };
    repo.append("a plant", SEGMENT, &["one"]);
    repo.commit("first");
    let signed = repo.git(&["cat-file", "commit", "HEAD"]).replacen("\n\n", "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n eA==\n -----END PGP SIGNATURE-----\n\n", 1);
    let commit = git(&repo.0, &["hash-object", "-t", "commit", "-w", "--stdin"], Some(signed.into_bytes())).unwrap();
    repo.git(&["reset", "-q", String::from_utf8(commit).unwrap().trim()]);
    let script = repo.0.join(".git").join("planted");
    std::fs::write(&script, "#!/bin/sh\necho ran > \"$(dirname \"$0\")/ran\"\n").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let script = script.display().to_string().replace('\\', "/");
    std::fs::write(repo.0.join(".git/info/attributes"), "* diff=planted filter=planted\n").unwrap();
    let quoted = format!("\"{script}\"");
    let settings = ["log.showSignature=true", "log.showRoot=false", "log.follow=true", "diff.relative=true", "diff.renames=copies"].map(|s| s.split_once('=').unwrap());
    let programs = [("gpg.program", &script), ("diff.external", &quoted), ("diff.planted.textconv", &quoted), ("diff.planted.command", &quoted), ("filter.planted.smudge", &quoted), ("filter.planted.clean", &quoted)];
    for (key, value) in settings.into_iter().chain(programs.map(|(key, value)| (key, value.as_str()))) {
        repo.git(&["config", key, value]);
    }
    assert_eq!(titles(&repo.folder(), SEGMENT, &["one"]), ["first"]);
    let ran = repo.0.join(".git").join("ran");
    assert!(!ran.exists());
    // The programs are ones git runs: the test would see it.
    repo.git(&["log"]);
    assert!(ran.exists());
}

/// 3,000 commits of 20 days with 6,000 lines.
#[test]
fn thousands_of_lines_and_commits_are_told_in_parts() {
    let Some(repo) = Repo::new("origins-many") else { return };
    const COMMITS: usize = 3000;
    const PER_DAY: usize = 150;
    let pad = "x".repeat(300);
    let line = |n: usize| format!("{{\"seq\":{n},\"of\":\"{pad}\"}}");
    let segment = |commit: usize| format!("1/2026-11-{:02}-a1b2.jsonl", 1 + commit / PER_DAY);
    let (mut input, mut content) = (String::new(), String::new());
    for commit in 0..COMMITS {
        if commit % PER_DAY == 0 {
            content.clear();
        }
        content += &format!("{}\n{}\n", line(2 * commit), line(2 * commit + 1));
        let title = format!("c{commit}");
        input += &format!("commit refs/heads/start\ncommitter Test <test@example.com> {} +0000\ndata {}\n{title}\n", 1_790_000_000 + commit, title.len());
        input += &format!("M 100644 inline a plant/{DIR}/{}\ndata {}\n{content}\n", segment(commit), content.len());
    }
    git(&repo.0, &["fast-import", "--quiet", "--force"], Some(input.into_bytes())).unwrap();
    let wanted: Vec<Wanted> = (0..2 * COMMITS).map(|n| (segment(n / 2), line_key(line(n).as_bytes()))).collect();
    let (start, mut parts, mut first) = (Instant::now(), Vec::new(), None);
    origins(&repo.folder(), ENTRY, &wanted, &mut |part| {
        first.get_or_insert_with(|| start.elapsed());
        parts.push(part);
    }, &|| false)
    .unwrap();
    let took = start.elapsed();
    eprintln!("{} lines of {COMMITS} commits: the first part after {first:?}, all after {took:?}", wanted.len());
    assert!(took < timing::limit(Duration::from_secs(400)), "{took:?}");
    assert_eq!(parts.len(), COMMITS / PER_DAY, "one part per segment");
    assert!(parts[0].iter().all(|(at, _)| wanted[*at].0 == segment(COMMITS - 1)), "the newest first");
    for (at, origin) in parts.into_iter().flatten() {
        assert!(matches!(&origin, Origin::Commit(commit) if commit.title == format!("c{}", at / 2)), "{at}: {origin:?}");
    }
    // Cancelled, it tells no more: before git is done, and between two segments.
    let mut told = 0;
    origins(&repo.folder(), ENTRY, &wanted, &mut |_| told += 1, &|| true).unwrap();
    assert_eq!(told, 0);
    let told = std::cell::Cell::new(0);
    origins(&repo.folder(), ENTRY, &wanted, &mut |_| told.set(told.get() + 1), &|| told.get() == 2).unwrap();
    assert_eq!(told.get(), 2);
}
