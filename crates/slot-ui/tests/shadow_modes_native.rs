//! Native comparison of all four modes using PR #151's shape renderer.
//! Historical V6.5 remains covered by cartridge_shadow_preview.
#![cfg(target_os = "linux")]
use std::{path::{Path, PathBuf}, fs};
use slot_gfx::{Compositor, Draw, TestEgl, TexId, OUT_H, out_w};
use slot_store::{Cart, Outline, Platform, ShellChoice, ShellFinish};
use slot_ui::cartridge_shadow::{self, ShadowKind};
use slot_ui::{CartFace, Face, Shelf, MosaicTheme, MosaicLook};

fn preview_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(rgba.len(), (w*h*4) as usize);
    // read_frame's RGB is already composited against the wallpaper. Sprite
    // blending leaves a non-opaque framebuffer alpha; exporting it applies
    // transparency a second time in image viewers, producing white fringes
    // and pale shadows on dark themes. A full-screen preview must be opaque.
    // Discard that alpha, without changing RGB or the actual sprite textures.
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| p[..3].iter().copied()).collect();
    let mut encoded = Vec::new();
    {
        let mut e = png::Encoder::new(&mut encoded, w, h);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&rgb).unwrap();
    }
    encoded
}

fn png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    fs::write(path, preview_png(w, h, rgba)).unwrap();
}

fn upload(gpu: &mut Compositor, face: &CartFace) -> TexId {
    let (w,h) = face.texels();
    gpu.create_texture(w,h,&face.rgba)
}

fn asset(root: &Path, gpu: &mut Compositor, path: &str) -> TexId {
    let bytes = fs::read(root.join(path)).unwrap();
    let (rgba,w,h) = slot_ui::decode_png(&bytes).unwrap();
    gpu.create_texture(w,h,&rgba)
}

struct Scene {
    name: &'static str, platform: Platform, shelf: usize, theme: MosaicTheme,
    names: [&'static str;5], bars: [&'static str;2],
}

#[test]
fn export_integrated_shadow_modes() {
    let Ok(dir) = std::env::var("INTEGRATED_SHADOW_DIR") else { return; };
    let dir = PathBuf::from(dir);
    fs::create_dir_all(&dir).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scenes = [
        Scene {name:"snes-original",platform:Platform::Snes,shelf:4,theme:MosaicTheme::Original,
            names:["Super Mario Kart (USA)","Super Mario World (USA)","Ninja Gaiden Trilogy (USA)","Super Metroid (USA)","F-Zero (USA)"],
            bars:["assets/home/slot_back_snes.png","assets/home/slot_front_snes.png"]},
        Scene {name:"pico8-original",platform:Platform::Pico8,shelf:12,theme:MosaicTheme::Original,
            names:["Celeste","Alpaca","Breakout Hero","Splore","Pico Racer"],
            bars:["assets/home/slot_back_p8.png","assets/home/slot_front_p8.png"]},
        Scene {name:"gba-dark",platform:Platform::Gba,shelf:0,theme:MosaicTheme::Dark,
            names:["Golden Sun (USA)","Metroid Fusion (USA)","Pokemon Emerald (USA)","Wario Land 4 (USA)","Mario Kart (USA)"],
            bars:["assets/slot_back_gba_dark.png","assets/slot_front_gba_dark.png"]},
        Scene {name:"gb-original",platform:Platform::Gb,shelf:1,theme:MosaicTheme::Original,
            names:["Super Mario Land (World)","Tetris (World)","Kirby's Dream Land (USA, Europe)","Donkey Kong (World)","Wario Land (World)"],
            bars:["assets/slot_back_gb.png","assets/slot_front_gb.png"]},
        Scene {name:"gbc-light",platform:Platform::Gbc,shelf:2,theme:MosaicTheme::Light,
            names:["Wario Land 3 (USA)","Pokemon Gold (USA)","Pokemon Crystal (USA)","Pokemon Silver (USA)","Shantae (USA)"],
            bars:["assets/slot_back_gbc_light.png","assets/slot_front_gbc_light.png"]},
        // Keep the old GBC fixture unchanged for V4 parity. Its absent ROM
        // header chooses a notched GB shell; explicitly exercise a clear,
        // rounded GBC shell in this additional scene.
        Scene {name:"gbc-clear-light",platform:Platform::Gbc,shelf:2,theme:MosaicTheme::Light,
            names:["Wario Land 3 (USA)","Pokemon Gold (USA)","Pokemon Crystal (USA)","Pokemon Silver (USA)","Shantae (USA)"],
            bars:["assets/slot_back_gbc_light.png","assets/slot_front_gbc_light.png"]},
        Scene {name:"neogeo-dark",platform:Platform::NeoGeo,shelf:13,theme:MosaicTheme::Dark,
            names:["Samurai Shodown","Metal Slug","Metal Slug 2","Metal Slug X","King of Fighters 98"],
            bars:["assets/home/slot_back_neogeo_dark.png","assets/home/slot_front_neogeo_dark.png"]},
        Scene {name:"snes-oled",platform:Platform::Snes,shelf:4,theme:MosaicTheme::Oled,
            names:["Super Mario Kart (USA)","Super Mario World (USA)","Ninja Gaiden Trilogy (USA)","Super Metroid (USA)","F-Zero (USA)"],
            bars:["assets/home/slot_back_snes_dark.png","assets/home/slot_front_snes_dark.png"]},
        Scene {name:"pico8-oled",platform:Platform::Pico8,shelf:12,theme:MosaicTheme::Oled,
            names:["Celeste","Alpaca","Breakout Hero","Splore","Pico Racer"],
            bars:["assets/home/slot_back_p8_dark.png","assets/home/slot_front_p8_dark.png"]},
    ];
    let surface = TestEgl::new();
    slot_ui::density::set_scale(1.0);
    slot_gfx::set_canvas_for_panel((720,720));
    let focus_gb = std::env::var("SHADOW_PREVIEW_FOCUS").is_ok_and(|value| value == "gb");
    for (panel,density,prefix) in [((720,720),1.0,""),((960,640),4.0/3.0,"kpa-")] {
      slot_ui::density::set_scale(density);
      for scene in scenes.iter().filter(|s| !focus_gb || matches!(s.platform, Platform::Gb | Platform::Gbc))
          .filter(|s| prefix.is_empty() || matches!(s.platform,Platform::Gba|Platform::Snes|Platform::Gbc)) {
        // The second pass exercises the KPA's 3:2 panel and native density.
        slot_gfx::set_canvas_for_panel(panel);
        let mut gpu = Compositor::new(&surface).unwrap();
        let (w,h) = (out_w(),OUT_H);
        let wallpaper = slot_ui::mosaic::mosaic(scene.shelf,scene.theme,
            MosaicLook{halo:0,blur:30},w,h).unwrap();
        let wall = gpu.create_texture(w,h,&wallpaper);
        let mut shelf = Shelf::new(scene.names.iter().map(|name| {
            let label = if *name=="Splore" {Some(root.join("assets/pico8/splore-label.png"))} else {None};
            let shell = if scene.name == "gbc-clear-light" {
                Some(ShellChoice { outline: Outline::Rounded, colour: [91, 162, 191], finish: ShellFinish::Clear })
            } else { slot_ui::home_shell(scene.platform,name,"","") };
            Cart {platform:scene.platform,stem:name.to_string(),title:name.to_string(),
                code:String::new(),rom:PathBuf::from(format!("{name}.rom")),label,
                shell,battery:false}
        }).collect());
        shelf.select(2);
        shelf.scroll=shelf.scroll_target();
        let mut faces = Vec::new();
        let mut handles = Vec::new();
        let mut references = Vec::new();
        for cart in &shelf.carts {
            let face = slot_ui::cart_face_with_material(cart,None);
            let tex = upload(&mut gpu,&face);
            let body = slot_ui::body_of(cart);
            gpu.set_texture_continuous(tex,matches!(body,slot_ui::Body::Gb(_)) || slot_ui::is_clear(cart));
            // Expected medium/strong preserve the original PR for opaque
            // shells and the intentional contour knockout for clear shells.
            let original_drop = cartridge_shadow::cartridge_drop(body);
            let drop_tex = gpu.create_shadow_texture(original_drop.w, original_drop.h, &original_drop.rgba);
            let expected_drop = if slot_ui::is_clear(cart) {
                cartridge_shadow::protected_drop(body).upload(&mut gpu)
            } else {
                cartridge_shadow::CastShadow::from_drop(slot_ui::DropShadow::new(drop_tex,&original_drop),1.0)
            };
            let soft = cartridge_shadow::render_pixels(cart,&face,
                cartridge_shadow::render_key(cart,ShadowKind::Soft)).unwrap().upload(&mut gpu);
            let drop = cartridge_shadow::render_pixels(cart,&face,
                cartridge_shadow::render_key(cart,ShadowKind::Drop)).unwrap().upload(&mut gpu);
            faces.push(tex);
            handles.push((soft,drop));
            references.push((tex,expected_drop));
        }
        // A physical shadow must stay black under every palette remap,
        // including a deliberately white paper colour. Exercise stationary,
        // fractional and rotated draws, as on a handheld during scrolling.
        let (soft,drop)=handles[2];
        for handle in [soft,drop] {
            for (offset,turn) in [(0.0,0.0),(0.37,0.0),(0.61,0.16)] {
                let ground = Draw::Rect{x:0.0,y:0.0,w:w as f32,h:h as f32,colour:[0.36,0.40,0.48,1.0]};
                let shadow = if turn == 0.0 { handle.draw(100.0+offset,100.0,140.0,120.0,0.8) }
                    else { handle.draw_turned(100.0+offset,100.0,140.0,120.0,0.8,turn) };
                if handle.contour_locked() {
                    assert_eq!(shadow, if turn == 0.0 {
                        handle.shifted(0.1).draw(100.0+offset,100.0,140.0,120.0,0.8)
                    } else { handle.shifted(0.1).draw_turned(100.0+offset,100.0,140.0,120.0,0.8,turn) },
                        "clear-shell contour must not detach during lift");
                }
                gpu.begin_frame();
                gpu.draw_list(&[ground,shadow]);
                let plain=gpu.read_frame();
                gpu.begin_frame();
                gpu.draw_list(&[ground,Draw::Ink(Some(slot_gfx::InkMap{paper:[1.0;3],ink:[0.2;3]})),shadow]);
                let mapped=gpu.read_frame();
                assert_eq!(plain,mapped,"physical shadow changed under Ink");
            }
        }
        shelf.set_faces(faces);
        for (i,(soft,drop)) in handles.into_iter().enumerate() {
            shelf.set_render_shadow(i,ShadowKind::Soft,soft);
            shelf.set_render_shadow(i,ShadowKind::Drop,drop);
        }
        let back=asset(&root,&mut gpu,scene.bars[0]);
        let front=asset(&root,&mut gpu,scene.bars[1]);
        shelf.set_cart_shadow_level(0);
        let mut bare=Vec::new();
        shelf.draw_row(None,0.0,0.0,1.0,&mut bare);
        let mut captures=Vec::new();
        for (level,name) in [(0,"off"),(1,"soft-pr151"),(2,"medium-pr151"),(3,"strong-pr151")] {
            shelf.set_cart_shadow_level(level);
            let mut list=Vec::new();
            slot_ui::draw_ground_tinted(Some(wall),0.0,&mut list);
            shelf.draw_row(None,0.0,0.0,1.0,&mut list);
            slot_ui::draw_empty_slot_with(Some((back,front)),&mut list);
            gpu.begin_frame();
            gpu.draw_list(&list);
            let actual=gpu.read_frame();
            png(&dir.join(format!("{prefix}{}-{}.png",scene.name,name)),w,h,&actual);
            // Independently assemble the historical draw order and compare RGB.
            let mut expected=Vec::new();
            slot_ui::draw_ground_tinted(Some(wall),0.0,&mut expected);
            if level>=1 {
                let strength=match level { 1 => 0.5, 2 => 0.75, _ => 1.0 };
                for draw in &bare {
                    if let Draw::Tex{x,y,w,h,tex,alpha}=*draw {
                        if let Some((_,shadow))=references.iter().find(|p|p.0==tex) {
                            expected.push(shadow.draw(x,y,w,h,alpha*strength));
                        }
                    }
                }
            }
            expected.extend_from_slice(&bare);
            slot_ui::draw_empty_slot_with(Some((back,front)),&mut expected);
            gpu.begin_frame();
            gpu.draw_list(&expected);
            let reference=gpu.read_frame();
            for (i,(a,b)) in actual.chunks_exact(4).zip(reference.chunks_exact(4)).enumerate() {
                assert_eq!(&a[..3],&b[..3],"{} {} pixel {}",scene.name,name,i);
            }
            captures.push(actual);
        }
        let mut combined=Vec::with_capacity((w*h*16) as usize);
        for y in 0..h as usize {
            let start=y*w as usize*4;
            let end=start+w as usize*4;
            for capture in &captures { combined.extend_from_slice(&capture[start..end]); }
        }
        png(&dir.join(format!("{prefix}{}-off-soft-medium-strong.png",scene.name)),w*4,h,&combined);
        println!("{prefix}{}: production shelf modes match their reference generators (clear shells protected)",scene.name);
        // Recreate the actual fractional cart poses in motion, comparing
        // every shadow level against OFF at the same pose and palette.
        for position in [0.0,0.37,0.71] {
            shelf.scroll=shelf.scroll_target()+position;
            for ink in [None,Some(slot_gfx::InkMap{paper:[0.85;3],ink:[0.25;3]})] {
                let mut baseline: Option<Vec<u8>>=None;
                for level in 0..=3 {
                    shelf.set_cart_shadow_level(level);
                    let mut list=Vec::new();
                    slot_ui::draw_ground_tinted(Some(wall),0.0,&mut list);
                    list.push(Draw::Ink(ink));
                    shelf.draw_row(None,0.0,0.0,1.0,&mut list);
                    list.push(Draw::Ink(None));
                    gpu.begin_frame();
                    gpu.draw_list(&list);
                    let frame=gpu.read_frame();
                    if let Some(off)=&baseline {
                        for (i,(a,b)) in off.chunks_exact(4).zip(frame.chunks_exact(4)).enumerate() {
                            assert!((0..3).all(|ch| b[ch]<=a[ch].saturating_add(1)),
                                "{prefix}{} mode {level} pos {position} brightens pixel {i}",scene.name);
                        }
                    } else { baseline=Some(frame); }
                }
            }
        }
      }
    }
    if !focus_gb { audit_material_edges(&surface,&dir); audit_slot_geometry(&surface,&dir); }
    slot_ui::density::set_scale(1.0);
    slot_gfx::set_canvas_for_panel((720,720));
}

// Audit the current production PR renderer independently of historical V6.5.
// OFF includes the actual drawing, so a light edge already there is not a
// cast shadow. Export all poses of the two reported moulds and an OFF/SOFT
// pair for each remaining mould, with explicit alpha-mask checks.
fn audit_material_edges(surface:&TestEgl,dir:&Path) {
    use slot_ui::{Body,GbShell,HomeMould};
    let mut fixtures=vec![
        ("gba",Platform::Gba,Outline::Auto,Body::Gba),
        ("gb",Platform::Gb,Outline::Notched,Body::Gb(GbShell::Notched)),
        ("gbc",Platform::Gbc,Outline::Rounded,Body::Gb(GbShell::Rounded)),
    ];
    fixtures.extend(HomeMould::ALL.map(|m|(m.name(),m.platform(),m.outline(),Body::Home(m))));
    let output=dir.join("material-contours");
    fs::create_dir_all(&output).unwrap();
    let mut report=String::from("Production material contour audit: OFF / SOFT / MEDIUM / STRONG; 1x and KPA 4/3x.\nBright bottom pixels in OFF describe visible artwork, not necessarily a defect.\n");
    let mut cases=0;
    for (density,panel) in [(1.0,(720,720)),(4.0/3.0,(960,640))] {
        slot_ui::density::set_scale(density);
        slot_gfx::set_canvas_for_panel(panel);
        for &(name,platform,outline,body) in &fixtures {
            let mut gpu=Compositor::new(surface).unwrap();
            let mask=match body {
                Body::Gba=>slot_ui::cart_shadow(),
                Body::Gb(shell)=>slot_ui::gb_cart_shadow(shell),
                Body::Home(m)=>slot_ui::home_cart_shadow(m),
            };
            for (finish_name,finish) in [("solid",ShellFinish::Solid),("clear",ShellFinish::Clear)] {
                let colour=if finish==ShellFinish::Clear {[91,162,191]}
                    else {slot_ui::home_shell(platform,"","","").map(|s|s.colour).unwrap_or([165,168,173])};
                let cart=Cart{platform,stem:format!("{name}-edge"),title:name.into(),code:String::new(),
                    rom:format!("{}{name}/edge",slot_ui::TEST_CART_SCHEME).into(),
                    label:None,battery:false,shell:Some(ShellChoice{outline,colour,finish})};
                assert_eq!(slot_ui::body_of(&cart),body);
                let (face,layers)=slot_ui::clear_cart_faces(&cart);
                for layer in std::iter::once(&face).chain(layers.iter().flatten()) {
                    assert_eq!(layer.texels(),mask.texels(),"{name} {finish_name} layer size");
                    for (i,(p,m)) in layer.rgba.chunks_exact(4).zip(mask.rgba.chunks_exact(4)).enumerate() {
                        assert!(p[3]<=m[3],"{name} {finish_name}: coverage outside body at {i}");
                    }
                }
                let (fw,fh)=face.texels();
                let bottom=face.rgba.chunks_exact((fw*4) as usize).rposition(|row| row.chunks_exact(4).any(|p|p[3]>127)).unwrap_or(0);
                let bright=face.rgba.chunks_exact((fw*4) as usize).enumerate()
                    .filter(|(y,_)|*y>=bottom.saturating_sub(3)&&*y<=bottom)
                    .flat_map(|(_,row)|row.chunks_exact(4))
                    .filter(|p|p[3]>200 && p[..3].iter().all(|&v|v>225)).count();
                assert!(bottom<fh as usize);
                let mut shelf=Shelf::new(vec![cart.clone()]);
                shelf.select(0);
                let tex=upload(&mut gpu,&face);
                gpu.set_texture_continuous(tex,matches!(body,Body::Gb(_)) || slot_ui::is_clear(&cart));
                shelf.set_faces(vec![tex]);
                for kind in [ShadowKind::Soft,ShadowKind::Drop] {
                    let shadow=cartridge_shadow::render_pixels(&cart,&face,cartridge_shadow::render_key(&cart,kind)).unwrap().upload(&mut gpu);
                    shelf.set_render_shadow(0,kind,shadow);
                }
                let (w,h)=(out_w(),OUT_H);
                let ground=Draw::Rect{x:0.0,y:0.0,w:w as f32,h:h as f32,colour:[0.22,0.25,0.30,1.0]};
                let mut captures=Vec::new();
                // Resting and slightly fractional poses at both densities.
                for (pose,position) in [("rest",0.0),("moving",0.37)] {
                    shelf.scroll=shelf.scroll_target()+position;
                    let mut off:Option<Vec<u8>>=None;
                    for level in 0..=3 {
                        shelf.set_cart_shadow_level(level);
                        let mut list=vec![ground];
                        shelf.draw_row(None,0.0,0.0,1.0,&mut list);
                        gpu.begin_frame();
                        gpu.draw_list(&list);
                        let frame=gpu.read_frame();
                        if let Some(baseline)=&off {
                            for (i,(a,b)) in baseline.chunks_exact(4).zip(frame.chunks_exact(4)).enumerate() {
                                assert!((0..3).all(|ch|b[ch]<=a[ch].saturating_add(1)),
                                    "{name} {finish_name} {density} {pose} level {level} brightened {i}");
                            }
                        } else { off=Some(frame.clone()); }
                        if density>1.0 && pose=="rest" && level<=1 { captures.push(frame); }
                    }
                }
                if captures.len()==2 {
                    let mut pair=Vec::with_capacity((w*h*8) as usize);
                    for y in 0..h as usize {
                        let start=y*w as usize*4; let end=start+w as usize*4;
                        for image in &captures { pair.extend_from_slice(&image[start..end]); }
                    }
                    png(&output.join(format!("{name}-{finish_name}-off-soft.png")),w*2,h,&pair);
                }
                report.push_str(&format!("{name} {finish_name} {density:.3}: coverage OK, shadows never brighten, source bottom bright pixels={bright}\n"));
                cases+=1;
            }
        }
    }
    assert_eq!(cases,29*2*2);
    fs::write(output.join("material-audit.txt"),&report).unwrap();
    println!("{report}");
}


// Compare the actual production bar assets in every theme. Keep each bar's
// original front/back layering and measure the connected open span around
// the centre at several depths (a decorative recess need not be rectangular).
fn audit_slot_geometry(surface:&TestEgl,dir:&Path) {
    use slot_ui::{Body,HomeMould,SlotChrome};
    let output=dir.join("slot-geometry");
    fs::create_dir_all(&output).unwrap();
    slot_ui::density::set_scale(4.0/3.0);
    slot_gfx::set_canvas_for_panel((960,640));
    let mut report=String::from("Slot geometry, 17 bar families / three themes.\nWidths are logical design targets; measured centre transparent spans vary by depth and artwork.\n");
    for family in 0..slot_ui::bitmaps::CONSOLE_SLOTS {
        for theme in 0..3 {
            let (back,front)=slot_ui::bitmaps::home_slot_png(family,theme);
            let (b,bw,bh)=slot_ui::native_png(back,720,58);
            let (f,fw,fh)=slot_ui::native_png(front,720,58);
            let refitted=slot_ui::refit_console_mouth(&f,fw,fh,family);
            let fitted=slot_ui::seal_slot_front(&refitted,fw,fh,family);
            assert_eq!(fitted.len(),f.len());
            if !matches!(family,15|16) {assert_eq!(fitted,f);}
            let filled=refitted.chunks_exact(4).zip(fitted.chunks_exact(4)).filter(|(a,b)|a[3]<b[3]).count();
            report.push_str(&format!("family {family:02}, theme {theme}, seam texels repaired {filled}\n"));
            let span=|pixels:&[u8],row:u32| {
                let centre=fw/2;
                let alpha=|x:u32| pixels[((row*fw+x)*4+3) as usize];
                if alpha(centre)>=128 {return 0.0;}
                let (mut l,mut r)=(centre,centre);
                while l>0 && alpha(l-1)<128 {l-=1;}
                while r+1<fw && alpha(r+1)<128 {r+=1;}
                (r-l+1) as f32*720.0/fw as f32
            };
            let rows:[u32;6]=[4,8,12,16,20,24].map(|y| (y as f32*fh as f32/58.0).round() as u32);
            report.push_str(&format!("family {family:02}, theme {theme}, target {:.0}, front spans before {:?}, after {:?}\n",
                slot_ui::slot_mouth_width(family),rows.map(|y|span(&f,y)),rows.map(|y|span(&fitted,y))));
            if !matches!(family,15|16) {continue;}
            let mould=if family==15 {HomeMould::NeoGeo} else {HomeMould::Pce};
            let cart=Cart{platform:mould.platform(),stem:mould.name().into(),title:mould.name().into(),
                code:String::new(),rom:format!("{}{}/geometry",slot_ui::TEST_CART_SCHEME,mould.name()).into(),
                label:None,battery:false,shell:slot_ui::home_shell(mould.platform(),"","","")};
            assert_eq!(slot_ui::body_of(&cart),Body::Home(mould));
            assert!(!slot_ui::is_clear(&cart));
            let face=slot_ui::cart_face_with_material(&cart,None);
            // Beta 4's original shell material is intentionally unchanged.
            // Only the foreground housing should occlude the moving cart.
            let mut gpu=Compositor::new(surface).unwrap();
            let face_tex=upload(&mut gpu,&face);
            let back_tex=gpu.create_texture(bw,bh,&slot_ui::refit_console_mouth(&b,bw,bh,family));
            let front_tex=gpu.create_texture(fw,fh,&fitted);
            let shelf=Shelf::new(vec![cart.clone()]);
            let (rest,scale)=shelf.selected_at();
            let shadow=cartridge_shadow::render_pixels(&cart,&face,
                cartridge_shadow::render_key(&cart,ShadowKind::Soft)).unwrap().upload(&mut gpu);
            let (w,h)=(out_w(),OUT_H);
            let mut frames=Vec::new();
            for seat in [0.0,0.2,0.42,0.7,1.0] {
                let mut list=vec![Draw::Rect{x:0.0,y:0.0,w:w as f32,h:h as f32,colour:[0.22,0.25,0.30,1.0]}];
                SlotChrome{cart:&cart,face:Some(face_tex),rest,scale,seat,alert:None,dim:0.0,screen:0.0,
                    game:false,over:false,slot_faces:Some((back_tex,front_tex))}
                    .draw_with_cast_shadow(&mut list,[None,None],None,None,false,Some(shadow));
                let at=list.iter().position(|d|matches!(d,Draw::Tex{tex,..} if *tex==face_tex)).unwrap();
                assert!(matches!(list[at],Draw::Tex{alpha,..} if alpha==1.0));
                assert!(list[at+1..].iter().any(|d|matches!(d,Draw::Tex{tex,..} if *tex==front_tex)),
                    "housing must occlude the seated cart");
                gpu.begin_frame();
                gpu.draw_list(&list);
                frames.push(gpu.read_frame());
            }
            let mut strip=Vec::with_capacity((w*h*20) as usize);
            for y in 0..h as usize {
                let lo=y*w as usize*4; let hi=lo+w as usize*4;
                for frame in &frames {strip.extend_from_slice(&frame[lo..hi]);}
            }
            png(&output.join(format!("{}-theme-{theme}-insertion.png",mould.name())),w*5,h,&strip);
        }
    }
    fs::write(output.join("slot-geometry.txt"),&report).unwrap();
    println!("{report}");
}
