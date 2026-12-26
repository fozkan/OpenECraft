use super::*;

#[test]
fn only_the_files_the_project_reader_needs_are_read_from_git() {
    assert_eq!(project_paths("P.oecproj"), ["P.oecproj", "project.json", "pages", "data", "library", "documents", "models"]);
    assert_eq!(project_paths("plant.oecp"), ["plant.oecp", "pages", "data", "files"]);
    assert!(reads_content("P.oecproj", "p.OECPROJ") && reads_content("P.oecproj", "pages/1.json"));
    assert!(!reads_content("P.oecproj", "documents/sheet.pdf") && !reads_content("plant.oecp", "files/ab12.step"));
}

#[test]
fn the_manifest_is_found_in_a_revision_whatever_its_case() {
    let names = ["Plant.oecproj".to_string(), "pages".to_string()];
    assert_eq!(entry_in(&names, "plant.oecproj"), "Plant.oecproj");
    assert_eq!(entry_in(&names, "Plant.oecproj"), "Plant.oecproj");
    assert_eq!(entry_in(&names, "other.oecproj"), "other.oecproj", "missing: named as asked");
}
