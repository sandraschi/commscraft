use super::*;
use std::path::PathBuf;

/// Tofu glyph guard: ensure UI source files contain only pure ASCII (zero broken Unicode boxes).
#[test]
fn glyph_allowlist_no_tofu_chars_in_ui_sources() {
    let files = [
        ("main.rs", include_str!("main.rs")),
        ("brand.rs", include_str!("brand.rs")),
        ("chat_dock.rs", include_str!("chat_dock.rs")),
        ("help_center.rs", include_str!("help_center.rs")),
        ("menu.rs", include_str!("menu.rs")),
        ("skins.rs", include_str!("skins.rs")),
        ("palette.rs", include_str!("palette.rs")),
        ("state.rs", include_str!("state.rs")),
        ("live.rs", include_str!("live.rs")),
        ("ui_prefs.rs", include_str!("ui_prefs.rs")),
        ("desktop.rs", include_str!("desktop.rs")),
        ("pages/chats.rs", include_str!("pages/chats.rs")),
        ("pages/chats_view.rs", include_str!("pages/chats_view.rs")),
        ("pages/today.rs", include_str!("pages/today.rs")),
        ("pages/outbox.rs", include_str!("pages/outbox.rs")),
        ("pages/fleet.rs", include_str!("pages/fleet.rs")),
        ("pages/bridge.rs", include_str!("pages/bridge.rs")),
        ("pages/ai_biz.rs", include_str!("pages/ai_biz.rs")),
        ("pages/discord.rs", include_str!("pages/discord.rs")),
        ("pages/channels.rs", include_str!("pages/channels.rs")),
        ("pages/social.rs", include_str!("pages/social.rs")),
        ("pages/settings.rs", include_str!("pages/settings.rs")),
    ];
    for (name, src) in files {
        for (line_idx, line) in src.lines().enumerate() {
            for ch in line.chars() {
                assert!(
                    ch.is_ascii(),
                    "non-ASCII glyph U+{:04X} found in {name}:{}",
                    ch as u32,
                    line_idx + 1
                );
            }
        }
    }
}

#[test]
fn in_process_parity_matches_l1_dispatch() {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let Ok(engine) = CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
    else {
        return;
    };
    let res = rt.block_on(engine.dispatch_ops("status", &json!({})));
    assert_eq!(res["success"], json!(true));
    assert_eq!(res["version"], json!(APP_VERSION));
}

#[test]
fn light_and_dark_skins_have_high_contrast() {
    for skin in skins::SkinKind::all() {
        let p = palette_for(skin);
        let bg_luma = (u32::from(p.bg.r()) + u32::from(p.bg.g()) + u32::from(p.bg.b())) / 3;
        let txt_luma = (u32::from(p.text.r()) + u32::from(p.text.g()) + u32::from(p.text.b())) / 3;
        let diff = bg_luma.abs_diff(txt_luma);
        assert!(
            diff >= 180,
            "skin {:?} contrast too low: bg={bg_luma} text={txt_luma}",
            skin
        );
    }
}

#[test]
fn headless_render_all_nine_pages_dark_and_light() {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let Ok(engine) = CommsEngine::open_in_memory(CommsConfig::for_test(PathBuf::from(":memory:")))
    else {
        return;
    };
    let _ = engine.store.store_inbound(
        commscraft_core::AdapterKind::Discord,
        "100",
        "u1",
        "sandra",
        "hello telemetry",
        7,
    );
    let mut state = AppState::new(Arc::new(engine), Arc::new(rt));
    let ctx = egui::Context::default();

    for skin in skins::SkinKind::all() {
        state.skin = skin;
        apply_skin(&ctx, skin);
        let pal = palette_for(skin);
        for page in Page::ALL {
            state.page = page;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 820.0),
                )),
                ..Default::default()
            };
            let mut full_output = ctx.run_ui(input, |ui| {
                egui::Panel::top("t").show(ui, |ui| menu::show_menu_bar(ui, &mut state));
                egui::CentralPanel::default().show(ui, |ui| match state.page {
                    Page::Chats => pages::chats_view::show(ui, &mut state, pal),
                    Page::Calls => pages::calls::show(ui, &mut state, pal),
                    Page::Needs => pages::needs::show(ui, &mut state, pal),
                    Page::Today => pages::today::show(ui, &mut state, pal),
                    Page::Outbox => pages::outbox::show(ui, &mut state, pal),
                    Page::Fleet => pages::fleet::show(ui, &mut state, pal),
                    Page::Bridge => pages::bridge::show(ui, &mut state, pal),
                    Page::AiBiz => pages::ai_biz::show(ui, &mut state, pal),
                    Page::Discord => pages::discord::show(ui, &mut state, pal),
                    Page::Telegram => pages::channels::show_telegram(ui, &mut state, pal),
                    Page::Slack => pages::channels::show_slack(ui, &mut state, pal),
                    Page::Social => pages::social::show(ui, &mut state, pal),
                    Page::Settings => pages::settings::show(ui, &mut state, pal),
                });
            });
            assert!(!full_output.shapes.is_empty());
            full_output.textures_delta.clear();
        }
    }
}

#[test]
fn ui_prefs_skin_mapping_and_defaults() {
    let mut prefs = ui_prefs::UiPrefs::default();
    assert_eq!(prefs.skin_kind(), skins::SkinKind::SlateDark);
    prefs.set_skin_kind(skins::SkinKind::CrispLight);
    assert_eq!(prefs.skin_kind(), skins::SkinKind::CrispLight);
    prefs.set_skin_kind(skins::SkinKind::MidnightIndigo);
    assert_eq!(prefs.skin_kind(), skins::SkinKind::MidnightIndigo);
    prefs.set_skin_kind(skins::SkinKind::WarmSand);
    assert_eq!(prefs.skin_kind(), skins::SkinKind::WarmSand);
}

#[test]
fn window_icon_is_64x64_rgba_with_opaque_pixels() {
    let icon = brand::window_icon_data();
    assert_eq!(icon.width, 64);
    assert_eq!(icon.height, 64);
    assert_eq!(icon.rgba.len(), 64 * 64 * 4);
    let opaque_pixels = icon
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();
    assert!(opaque_pixels > 2000);
}

#[test]
fn help_md_contains_all_seven_standard_sections_and_is_ascii() {
    let doc = help_center::HELP_MD_BODY;
    for section in [
        "## 1. Get Started",
        "## 2. Functions",
        "## 3. Usage (GUI, CLI & MCP)",
        "## 4. Tips & Tricks",
        "## 5. Common Pitfalls & Safety",
        "## 6. Planned Extensions",
        "## 7. Other Crafts",
    ] {
        assert!(doc.contains(section), "HELP.md missing section: {section}");
    }
    assert!(
        doc.is_ascii(),
        "HELP.md must be pure ASCII (no em-dashes or smart quotes)"
    );
}

#[test]
fn headless_render_help_center_all_tabs_and_dialogs() {
    let ctx = egui::Context::default();
    let pal = palette_for(skins::SkinKind::SlateDark);
    let mut dialog = Some(state::HelpDialog::HelpCenter);
    let mut tab = help_center::HelpTab::GetStarted;

    for next_tab in help_center::HelpTab::ALL {
        tab = next_tab;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            help_center::show_help_dialog(ui, &mut dialog, &mut tab, pal);
        });
        assert!(!out.shapes.is_empty());
        out.textures_delta.clear();
    }
    for d in [
        state::HelpDialog::Shortcuts,
        state::HelpDialog::Licenses,
        state::HelpDialog::About,
    ] {
        dialog = Some(d);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            help_center::show_help_dialog(ui, &mut dialog, &mut tab, pal);
        });
        assert!(!out.shapes.is_empty());
        out.textures_delta.clear();
    }
}
