use super::*;

fn entries(names: &[&str]) -> Vec<RomEntry> {
    let json: Vec<String> = names.iter().map(|n| format!(
        r#"{{"title":"{n}","platform":"GBA","uri":"content://roms/{n}.gba","code":"A{n}E"}}"#)).collect();
    serde_json::from_str(&format!("[{}]", json.join(","))).unwrap()
}

#[test]
fn new_roms_and_new_titles_join_the_shelves_in_place() {
    // The same ROMs with another title: taken in place too (beta19).
    let renamed = |names: &[&str], title: &str| {
        let mut list = entries(names);
        list[0].title = title.into();
        list
    };
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(1, Some(&entries(&["AA", "CC"]))).unwrap();
    let gba = Platform::Gba as usize;
    assert_eq!(engine.shelves[gba].carts.len(), 2);
    engine.shelves[gba].select(1);
    assert!(engine.update_library(2, Some(&entries(&["AA", "BB", "CC"]))));
    assert_eq!(engine.library_version, 2);
    let stems: Vec<&str> = engine.shelves[gba].carts.iter().map(|c| c.stem.as_str()).collect();
    assert_eq!(stems.len(), 3);
    assert_eq!(engine.shelves[gba].carts[engine.shelves[gba].index].rom,
               PathBuf::from("content://roms/CC.gba"), "the selected cart stays selected");
    assert!(engine.update_library(3, Some(&entries(&["CC", "BB", "AA"]))),
            "the very same carts sent again: nothing to rebuild");
    assert_eq!(engine.library_version, 3);
    assert!(engine.update_library(4, Some(&renamed(&["CC", "BB", "AA"], "Other"))),
            "the same ROMs with another title are taken in place, no rebuild");
    assert_eq!(engine.library_version, 4);
    assert!(engine.shelves[gba].carts.iter().any(|c| c.title == "Other"));
}

#[test]
fn a_clear_cart_opened_after_its_label_came_wears_that_label_on_its_lid() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(1, Some(&entries(&["AA", "CC"]))).unwrap();
    let gba = Platform::Gba as usize;
    engine.active = gba;
    engine.shelves[gba].select(0);
    let layers = || [0; 3].map(|_| slot_ui::CartFace { rgba: vec![255; 16], w: 2, h: 2 });
    engine.upload_clear_material((gba, 0), layers());
    assert!(engine.clear_layers().1.is_some());
    let rom = |index: usize, engine: &Engine| engine.shelves[gba].carts[index].rom.to_string_lossy().into_owned();
    let (mine, other) = (rom(0, &engine), rom(1, &engine));
    engine.reload_cart_label(&other);
    assert!(engine.clear_layers().1.is_some(), "another cart's label leaves this one alone");
    engine.reload_cart_label(&mine);
    assert!(engine.clear_layers().1.is_none(), "the layers with the old label are not shown again");
    engine.upload_clear_material((gba, 0), layers());
    engine.redraw_faces();
    assert!(engine.clear_layers().1.is_none(), "nor after labels came from the slot. folder");
}
