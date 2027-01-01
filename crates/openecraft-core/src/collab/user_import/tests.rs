use super::super::ProjectUser;
use super::*;

#[test]
fn a_table_gives_an_account_per_row() {
    let rows = rows("\u{feff}Name;Role;Groups;Full name;E-mail\nanna;Editor;Planning | Site;\"Berg; Anna\";\n".replace("E-mail", "email").as_str()).unwrap();
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!((r.row, r.name.as_str(), r.role), (2, "anna", Some(ProjectRole::Editor)));
    assert_eq!(r.groups.as_deref(), Some(&["Planning".to_string(), "Site".to_string()][..]));
    assert_eq!((r.profile.full_name.as_str(), &r.projects, &r.error), ("Berg; Anna", &None, &None));
}

#[test]
fn an_empty_cell_keeps_what_the_account_has() {
    let old = ProjectUser { name: "anna".into(), role: Some(ProjectRole::Editor), projects: vec!["Plant*".into()], profile: Profile { phone: "1".into(), code: "AB".into(), ..Default::default() }, ..Default::default() };
    let row = rows("name,role,phone,code,password\nANNA,,2,,secret-password\n").unwrap().remove(0);
    let update = row.update(Some(&old));
    assert_eq!((update.role, update.projects, update.groups, update.password), (old.role, old.projects, None, None));
    assert_eq!(update.profile, Some(Profile { phone: "2".into(), code: "AB".into(), ..Default::default() }));
    assert_eq!(row.update(None).password.as_deref(), Some("secret-password"));
}

#[test]
fn tables_that_cannot_be_read_say_why() {
    assert!(rows("").unwrap_err().contains("'name'"));
    assert!(rows("name;colour\na;red\n").unwrap_err().contains("colour"));
    assert!(rows("name;name\na;b\n").unwrap_err().contains("twice"));
    let r = rows("name;role\na;boss\nb;viewer\nB;viewer\n").unwrap();
    assert!(r[0].error.as_ref().unwrap().contains("boss") && r[1].error.is_none() && r[2].error.as_ref().unwrap().contains("twice"));
    let many: String = std::iter::once("name\n".to_string()).chain((0..=MAX_USERS).map(|i| format!("u{i}\n"))).collect();
    assert!(rows(&many).is_err());
}
