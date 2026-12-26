use super::{name_initials, source_initials};

#[test]
fn name_initials_handles_edge_cases() {
    assert_eq!(name_initials(""), "R");
    assert_eq!(name_initials("   "), "R");
    assert_eq!(name_initials("---"), "R");
    assert_eq!(name_initials("a"), "A");
    assert_eq!(name_initials("app"), "AP");
    assert_eq!(name_initials("PhotoCraft"), "PC");
    assert_eq!(name_initials("craft-launcher"), "CL");
    assert_eq!(name_initials("foo_bar.baz"), "FB");
    assert_eq!(name_initials("myAwesomeApp"), "MA");
    assert_eq!(name_initials("figCraft"), "FC");
    assert_eq!(name_initials("iOS"), "IO");
    assert_eq!(name_initials("README"), "RE");
    assert_eq!(name_initials("@octocat"), "OC");
}

#[test]
fn source_initials_handles_handles_and_multiword_names() {
    assert_eq!(source_initials(""), "S");
    assert_eq!(source_initials("   "), "S");
    assert_eq!(source_initials("@---"), "S");
    assert_eq!(source_initials("octocat"), "O");
    assert_eq!(source_initials("@github"), "G");
    assert_eq!(source_initials("ArtCraft Studio"), "AS");
    assert_eq!(source_initials("craft-org"), "CO");
}
