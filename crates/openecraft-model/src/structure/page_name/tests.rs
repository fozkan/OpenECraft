use super::*;
use crate::model::{Page, PageKind};
use crate::structure::{find_page, PageNumbers};

fn project(pages: &[(&str, &str)]) -> Project {
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    for (k, (function, name)) in pages.iter().enumerate() {
        let mut pg = Page::new(k as u64 + 1, name, "", PageKind::Schematic);
        pg.function = (*function).into();
        prj.pages.push(pg);
    }
    prj
}

#[test]
fn a_name_several_pages_have_fails_with_a_typed_error_naming_them() {
    let prj = project(&[("A1", "1"), ("A2", "1"), ("A2", "2")]);
    let err = find_page(&prj, "1").unwrap_err();
    assert_eq!(err, PageNameError::Ambiguous { name: "1".into(), pages: vec!["=A1/1".into(), "=A2/1".into()] });
    assert_eq!(err.kind(), ErrorKind::NameConflict);
    let text = String::from(err);
    assert!(text.contains("=A1/1") && text.contains("=A2/1"), "{text}");
    assert_eq!(openecraft_base::error_kind::kind_of(&text), ErrorKind::NameConflict);
}

#[test]
fn a_taken_name_names_the_page_that_has_it() {
    let mut prj = project(&[("A1", "1"), ("", "2")]);
    assert_eq!(check(&prj, None, " 2 ", ""), Err(PageNameError::Taken { name: "2".into(), page: "2".into() }));
    assert_eq!(check(&prj, None, "1", ""), Err(PageNameError::Taken { name: "1".into(), page: "=A1/1".into() }));
    assert_eq!(check(&prj, Some(1), "2", "").as_deref(), Ok("2"), "the page itself does not take its name");
    prj.structures.page_numbers = PageNumbers::PerDesignation;
    assert_eq!(check(&prj, None, "1", "").as_deref(), Ok("1"), "per designation another structure may have it");
}

#[test]
fn the_form_of_a_name_is_checked_with_its_own_kind() {
    let prj = project(&[]);
    assert_eq!(check(&prj, None, "  ", ""), Err(PageNameError::Empty));
    for (name, err) in [
        (".a", PageNameError::EmptyCounter(".a".into())),
        ("3.", PageNameError::IncorrectSubcounter("3.".into())),
        ("3..a", PageNameError::IncorrectSubcounter("3..a".into())),
        ("3/4", PageNameError::IncorrectParts("3/4".into())),
        ("3,4", PageNameError::IncorrectParts("3,4".into())),
        ("=A1", PageNameError::IncorrectParts("=A1".into())),
        ("&EFS", PageNameError::IncorrectParts("&EFS".into())),
    ] {
        assert_eq!(check(&prj, None, name, ""), Err(err.clone()), "{name}");
        assert_eq!(err.kind(), ErrorKind::OutOfRange);
    }
    for name in ["3", "3.a", "1.2.a", "C-1", "12A"] {
        assert_eq!(check(&prj, None, name, "").as_deref(), Ok(name));
    }
}

#[test]
fn the_page_separator_of_the_project_is_part_of_a_name() {
    let mut prj = project(&[]);
    prj.structures.page_separator = Some(",".into());
    assert_eq!(check(&prj, None, "C,1", "").as_deref(), Ok("C,1"));
    assert_eq!(check(&prj, None, "C;1", ""), Err(PageNameError::IncorrectParts("C;1".into())));
    assert_eq!(check(&prj, None, "C/1", ""), Err(PageNameError::IncorrectParts("C/1".into())));
}
