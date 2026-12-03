//! Shared native editing session for selections, metadata confirmations and ordering.
//! Never deletes ROMs, artwork or save data. Writes run through the organizer worker.
use super::*;
use serde_json::{json,Value};

type Face=(slot_gfx::TexId,u32,u32);

pub(super) enum EditMode {
    Select{keys:Vec<String>,action:Option<usize>},
    Confirm{title:String,notice:String,command:Value,started:Instant,accepted:Option<Instant>,
        back:Option<Vec<String>>,rack:Option<usize>},
    /// Games moved on the carousel itself, as in slot. original (beta17):
    /// the shelf takes each new order at once, neighbours sliding past.
    MoveGame{rack:usize,id:String,keys:Vec<String>,picked:Vec<String>,original:Vec<slot_store::Cart>,
        from:usize,initial_gap:usize,to:usize,started:Instant},
}

pub(super) struct EditFaces {
    title:(String,Face),
    action_face:Option<(String,Face)>,
    footer:Vec<(slot_gfx::TexId,u32)>,
    /// Each button's key, for a tap on it (beta17.1).
    footer_keys:Vec<&'static str>,
    footer_key:String,
    footer_pool:Vec<slot_gfx::TexId>,
    /// The title and buttons they replace, fading out over 120 ms as the
    /// new ones fade in (beta20); each keeps its own textures meanwhile.
    title_prev:Option<(Face,Instant)>,
    title_spare:Option<slot_gfx::TexId>,
    footer_prev:Vec<(slot_gfx::TexId,u32)>,
    footer_prev_at:Option<Instant>,
    footer_spare:Vec<slot_gfx::TexId>,
}
/// The title's and buttons' crossfade.
const SWAP_S:f32=0.12;
fn update_pill(gpu:&mut Compositor,slot:&mut (String,Face),text:String,light:bool) {
    let key=format!("{light}:{text}");
    if slot.0==key{return;}
    let f=pill(&text,light);
    gpu.update_face(slot.1.0,&f);
    *slot=(key,(slot.1.0,f.w,f.h));
}
fn pill(text:&str,light:bool)->slot_ui::UndoFace {
    slot_ui::feedback_pill_face(text,out_w().saturating_sub(24).min(620),slot_ui::FEEDBACK_PILL_H,
        if light {slot_ui::FeedbackTone::ShelfLight}else{slot_ui::FeedbackTone::ShelfDark},
        edit_glyph(text))
}
/// Each editing step says what it does with its own icon, not one grid for all.
fn edit_glyph(text:&str)->slot_ui::FeedbackGlyph {
    use slot_ui::FeedbackGlyph as G;
    if text.contains("SELECTED") {G::Check}
    else if text.starts_with("ADD TO COLLECTION") {G::Add}
    else if text.starts_with("REMOVE FROM COLLECTION") {G::Remove}
    else if text.starts_with("HIDE") {G::Hidden}
    else if text.starts_with("MOVE") {G::Move}
    else if text.contains("FAVORITES") {G::Star}
    else {G::Grid}
}
/// "1 GAME", "2 GAMES": a selection always starts with one game.
pub(super) fn games(n:usize)->String { if n==1 {"1 GAME".into()} else {format!("{n} GAMES")} }
fn action_name(action:usize,n:usize)->String {
    match (action,n) {
        (2,1)=>"HIDE GAME".into(),
        (3,1)=>"MOVE GAME".into(),
        _=>ACTION_NAMES[action].into(),
    }
}
pub(super) fn collection_hint_face(key:&str,label:&str,swap:bool,light:bool)->slot_ui::UndoFace {
    let ink=if light {menu_style::MenuPalette::LIGHT.ink.unwrap_or([23,23,25])}else{[246,244,239]};
    if key=="SWAP" {slot_ui::arrows_hint_face_ink(label,ink)}
    else {slot_ui::hint_face_ink(crate::controls::menu_keycap(key,swap),label,ink)}
}
/// The buttons centred with equal gaps, as everywhere else (beta17: the
/// core board's three fixed places left one gap twice another).
pub(super) fn draw_collection_hints(hints:&[(slot_gfx::TexId,u32)],alpha:f32,out:&mut Vec<Draw>) {
    let gap=LEGEND_GAP;
    let total=hints.iter().map(|(_,w)|w.saturating_sub(HINT_EDGE) as f32).sum::<f32>()
        +gap*hints.len().saturating_sub(1) as f32;
    let scale=((out_w() as f32-24.0)/total.max(1.0)).min(1.0);
    let mut x=((out_w() as f32-total*scale)/2.0).round();
    for &(tex,w) in hints {
        let h=HINT_H as f32*scale;
        out.push(Draw::Tex{x:x.round(),y:386.0+(HINT_H as f32-h)/2.0,w:w as f32*scale,h,tex,alpha});
        x+=(w.saturating_sub(HINT_EDGE) as f32+gap)*scale;
    }
}
fn draw_text(out:&mut Vec<Draw>,face:Face,y:f32,alpha:f32) {
    let (tex,w,h)=face;
    let k=(out_w() as f32*0.92/w.max(1) as f32).min(1.0);
    let (w,h)=(w as f32*k,h as f32*k);
    out.push(Draw::Tex{x:(out_w() as f32-w)/2.0,y:y-h/2.0,w,h,tex,alpha});
}
const ACTION_NAMES:[&str;6]=["ADD TO COLLECTION","REMOVE FROM COLLECTION","HIDE GAMES","MOVE GAMES","ADD TO FAVORITES","REMOVE FROM FAVORITES"];
fn move_order<T:Clone>(row:&[T],from:usize,to:usize)->Vec<T> {
    let mut next=row.to_vec();
    if from<next.len()&&to<next.len(){let item=next.remove(from);next.insert(to,item);}
    next
}
impl Engine {
    pub(super) fn current_edit_key(&self)->Option<String> {
        let uri=self.selected_rom_uri()?;
        if self.selected_test_cart() || core_selection::is_splore(&uri) {return None;}
        Some(crate::organizer::game_id(self.current_cart_platform(),&uri))
    }
    /// SELECT held, or a finger held on a cart (beta17): the edit mode.
    /// Nothing marked yet; hidden games come back as ghosts.
    pub(super) fn begin_collection_selection(&mut self,key:String) {
        if self.current_edit_key().as_deref()!=Some(key.as_str()){return;}
        self.shelves[self.active].release_hold();
        self.cancel_shelves_triggers();
        self.collection_edit_fan.clear();
        self.collection_edit_started=Instant::now();
        self.collection_edit=Some(EditMode::Select{keys:Vec::new(),action:None});
        self.set_edit_ghosts(true);
    }
    /// Hidden games on the shelves (as ghosts) while editing, or not: the
    /// shelves are built again in place only if some game is hidden.
    pub(super) fn set_edit_ghosts(&mut self,on:bool) {
        if SHOW_HIDDEN.swap(on,Ordering::AcqRel)!=on && !self.organization.hidden_games.is_empty() {
            RESHELVE.store(true,Ordering::Release);
        }
    }
    fn is_ghost_key(&self,key:&str)->bool {
        self.shelves[self.active].carts.iter().find(|cart|
            crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy())==key)
            .is_some_and(|cart|self.ghosts.contains(&cart.rom))
    }
    /// Y in the edit mode: the marked games, or the one in the middle,
    /// hidden at once, or shown again if they all were hidden.
    fn edit_hide(&mut self,keys:&[String]) {
        let targets:Vec<String>=if keys.is_empty(){self.current_edit_key().into_iter().collect()}else{keys.to_vec()};
        if targets.is_empty(){return;}
        let show=targets.iter().all(|k|self.is_ghost_key(k));
        let notice=match (show,targets.len()) {
            (true,1)=>"Game shown".to_owned(),(true,n)=>format!("{n} games shown"),
            (false,1)=>"Game hidden".to_owned(),(false,n)=>format!("{n} games hidden"),
        };
        self.open_organizer(json!({"page":"native_edit","notice":notice,
            "command":{"action":"hide_game","keys":targets,"enabled":!show}}));
    }
    fn edit_confirm(&mut self,title:&str,notice:String,command:Value,back:Option<Vec<String>>,rack:Option<usize>) {
        if back.is_none(){self.collection_edit_fan.clear();}
        self.collection_edit=Some(EditMode::Confirm{title:title.into(),notice,command,started:Instant::now(),accepted:None,back,rack});
    }
    pub(super) fn confirm_remove_current(&mut self,keys:Vec<String>,back:Option<Vec<String>>) {
        let Some(c)=self.active.checked_sub(COLLECTION_BASE).and_then(|slot|self.organization.collection(slot)) else {return;};
        let keys:Vec<_>=keys.into_iter().filter(|k|c.games.contains(k)).collect();
        if keys.is_empty(){return;}
        let (id,name)=(c.id.clone(),c.name.clone());
        self.edit_confirm("REMOVE FROM COLLECTION",format!("Removed from {name}"),
            json!({"action":"membership","id":id,"keys":keys,"enabled":false}),back,None);
    }
    pub(super) fn confirm_hide_shelf(&mut self,rack:usize) {
        let (title,notice,command)=if let Some(c)=rack.checked_sub(COLLECTION_BASE).and_then(|s|self.organization.collection(s)) {
            ("HIDE COLLECTION",format!("{} hidden",c.name),json!({"action":"hide_collection","id":c.id}))
        }else if let Some(p)=if rack==VIDEO_RACK{Some(&Platform::Gba)}else{Platform::ALL.get(rack)} {
            ("HIDE SYSTEM",format!("{} hidden",p.name()),json!({"action":"hide_system","key":p.dir_name().to_ascii_lowercase()}))
        }else{return;};
        self.edit_confirm(title,notice,command,None,Some(rack));
    }
    /// Resolve portable selections once on entering the action chooser,
    /// never for each frame. Prefer the visible rack for already cached faces.
    pub(super) fn selection_positions(&self,keys:&[String])->Vec<(usize,usize)> {
        let mut wanted:std::collections::HashSet<&str>=keys.iter().map(String::as_str).collect();
        let mut found=std::collections::HashMap::new();
        for rack in std::iter::once(self.active).chain(0..Platform::ALL.len()).chain(std::iter::once(VIDEO_RACK)) {
            if let Some(shelf)=self.shelves.get(rack) {
                for (i,cart) in shelf.carts.iter().enumerate() {
                    let key=crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy());
                    if wanted.remove(key.as_str()){found.insert(key,(rack,i));}
                    if wanted.is_empty(){break;}
                }
            }
            if wanted.is_empty(){break;}
        }
        keys.iter().filter_map(|key|found.get(key).copied()).collect()
    }
    fn favorite_selection(&self,keys:&[String])->(Vec<String>,usize) {
        let mut uris=Vec::new();
        let mut starred=0;
        let favorites:std::collections::HashSet<_>=self.shelves[FAVORITES_RACK].carts.iter().map(|c|&c.rom).collect();
        for (rack,i) in self.selection_positions(keys) {
            let cart=&self.shelves[rack].carts[i];
            if favorites.contains(&cart.rom){starred+=1;}
            uris.push(cart.rom.to_string_lossy().into_owned());
        }
        (uris,starred)
    }
    fn available_actions(&self,keys:&[String])->Vec<usize> {
        if keys.is_empty(){return Vec::new();}
        let add=!crate::collection_editing::choices(self.organization.visible_collections()
            .map(|c|(c.id.as_str(),&c.games)),keys,
            self.organization.collections.len()<crate::organizer::MAX_COLLECTIONS).is_empty();
        let c=self.active.checked_sub(COLLECTION_BASE).and_then(|s|self.organization.collection(s));
        let remove=c.is_some_and(|c|keys.iter().all(|k|c.games.contains(k)));
        let move_games=remove && keys.len()<self.shelves[self.active].carts.len()
            && keys.iter().all(|k|self.shelves[self.active].carts.iter()
                .any(|cart|crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy())==*k));
        let (uris,starred)=self.favorite_selection(keys);
        let all_present=uris.len()==keys.len();
        crate::collection_editing::actions(add,remove,true,move_games,
            all_present && starred<uris.len(),
            all_present && self.active==FAVORITES_RACK && starred==uris.len())
    }
    fn begin_move_game(&mut self,picked:Vec<String>) {
        let rack=self.active;
        let Some(c)=rack.checked_sub(COLLECTION_BASE).and_then(|s|self.organization.collection(s))else{return;};
        let id=c.id.clone();
        let shelf=&self.shelves[rack];
        let keys:Vec<_>=shelf.carts.iter().map(|cart|crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy())).collect();
        if picked.is_empty() || picked.len()>=keys.len() || !picked.iter().all(|k|keys.contains(k)){return;}
        let initial_gap=keys.iter().take_while(|k|!picked.contains(k)).count();
        let original=shelf.carts.clone();
        let from=shelf.index;
        // The first moved game in the middle, then the others gather to it.
        if let Some(first)=keys.iter().position(|k|picked.contains(k)) {
            if first!=from {self.shelves[rack].select(first);}
        }
        self.shelves[rack].release_hold();
        self.live_order(rack,&keys,&picked,&original,initial_gap,true);
        self.collection_edit_started=Instant::now();
        self.collection_edit=Some(EditMode::MoveGame{rack,id,keys,picked,original,from,initial_gap,to:initial_gap,started:Instant::now()});
    }
    /// The shelf in the order with the moved games at `gap`, at once and
    /// animated, the first moved game kept in the middle.
    fn live_order(&mut self,rack:usize,keys:&[String],picked:&[String],original:&[slot_store::Cart],gap:usize,animated:bool) {
        let order=crate::collection_editing::move_group(keys,picked,gap);
        let by_key:std::collections::HashMap<&String,&slot_store::Cart>=keys.iter().zip(original.iter()).collect();
        let carts:Vec<slot_store::Cart>=order.iter().filter_map(|k|by_key.get(k).map(|c|(*c).clone())).collect();
        if carts.len()!=original.len() || self.shelves[rack].carts==carts {return;}
        let first=order.iter().position(|k|picked.contains(k)).unwrap_or(0);
        self.cart_render.invalidate_shelf(rack);
        let moves=if animated {self.shelves[rack].update_carts_animated(carts)} else {self.shelves[rack].update_carts(carts)};
        self.rekey_rack_visuals(rack,&moves);
        if self.shelves[rack].index!=first {self.shelves[rack].select(first);}
    }
    fn edit_navigate(&mut self,code:i32,pressed:bool) {
        let ms=self.born.elapsed().as_millis() as u64;
        match (code,pressed) {
            (21,true)=>self.shelves[self.active].hold_left(ms),(22,true)=>self.shelves[self.active].hold_right(ms),
            (21,false)=>self.shelves[self.active].release_left(),(22,false)=>self.shelves[self.active].release_right(),
            (19,true)=>self.shelves[self.active].hold_up(ms),(20,true)=>self.shelves[self.active].hold_down(ms),
            (19,false)=>self.shelves[self.active].release_up(),(20,false)=>self.shelves[self.active].release_down(),
            (102|103,true)=>{
                let next=self.next_shelf(self.active,if code==102{-1}else{1});
                self.shelves[self.active].release_hold();self.active=next;
                self.platform_shown_at=Some(Instant::now());
            }
            (104|105,true)=>self.flip_collection_group(usize::from(code==105)),
            _=>{}
        }
        self.last_cart_navigation=Instant::now();
    }
    pub(super) fn collection_edit_key(&mut self,code:i32,pressed:bool)->bool {
        let Some(mode)=self.collection_edit.take() else {return false;};
        let code=crate::controls::menu_action(code,self.controls.menu_swap_ab);
        match mode {
            EditMode::Select{mut keys,mut action}=>{
                // The release of the SELECT that opened the edit mode.
                if code==109 && !pressed && self.organizer_hold_fired==Some(109) {self.organizer_hold_fired=None;}
                if action.is_none()&&matches!(code,19..=22|102..=105) {
                    self.edit_navigate(code,pressed);
                }else if pressed {
                    match (action,code) {
                        // SELECT marks (beta17): Y, START and A act on the
                        // marked games, or the one in the middle.
                        (None,109)=>{
                            if let Some(key)=self.current_edit_key() {
                                let marked=if let Some(i)=keys.iter().position(|k|k==&key){keys.remove(i);false}
                                    else if keys.len()<4096{keys.push(key);true}else{false};
                                // It rises or comes down in 120 ms (beta20).
                                if let Some(rom)=self.selected_rom_uri() {
                                    self.shelves[self.active].play(std::path::Path::new(&rom),
                                        if marked {slot_ui::CartFx::Raise} else {slot_ui::CartFx::Lower});
                                }
                            }
                        }
                        // A moves the marked games (fanned behind the first)
                        // or the one in the middle, live, in a collection.
                        (None,96)=>{
                            if self.active>=COLLECTION_BASE {
                                let picked=if keys.is_empty(){self.current_edit_key().into_iter().collect()}else{keys.clone()};
                                if !picked.is_empty() {
                                    self.begin_move_game(picked);
                                    if self.collection_edit.is_some(){return true;}
                                }
                            }
                        }
                        (None,100)=>{
                            self.edit_hide(&keys);
                            keys.clear();
                        }
                        (None,108)=>{
                            let picked=if keys.is_empty(){self.current_edit_key().into_iter().collect()}else{keys.clone()};
                            self.shelves[self.active].release_hold();
                            let actions=self.available_actions(&picked);
                            if let Some(&first)=actions.first(){
                                keys=picked;
                                self.collection_edit_fan=self.selection_positions(&keys).into_iter().take(5).collect();
                                self.collection_edit_started=Instant::now();
                                action=Some(first);
                            }
                        },
                        (None,97|110)=>{
                            self.shelves[self.active].release_hold();
                            self.set_edit_ghosts(false);
                            return true;
                        }
                        (Some(_),97|110)=>{action=None;keys.clear();},
                        (Some(a),21|19|22|20)=>{
                            let available=self.available_actions(&keys);
                            let at=available.iter().position(|&id|id==a).unwrap_or(0);
                            action=available.get(crate::collection_editing::step_pick(at,
                                if matches!(code,21|19){-1}else{1},available.len())).copied();
                        },
                        (Some(a),96)=>{
                            if !self.available_actions(&keys).contains(&a) {
                                self.collection_edit=Some(EditMode::Select{keys,action:None});
                                return true;
                            }
                            match a {
                                0=>{
                                    self.open_collection_picker_many(self.selected_rom_uri().unwrap_or_default(),keys.clone(),true);
                                    if self.collection_picker.is_some(){return true;}
                                },
                                1=>{self.confirm_remove_current(keys.clone(),Some(keys.clone()));if self.collection_edit.is_some(){return true;}},
                                2=>{self.edit_confirm(&action_name(2,keys.len()),format!("{} hidden",games(keys.len()).to_lowercase()),
                                    json!({"action":"hide_game","keys":keys}),Some(keys.clone()),None);return true;}
                                3=>{self.begin_move_game(keys.clone());if self.collection_edit.is_some(){return true;}},
                                4|5=>{
                                    let (uris,_)=self.favorite_selection(&keys);
                                    let enabled=a==4;
                                    self.edit_confirm(&action_name(a,keys.len()),if enabled{"Added to Favorites".into()}else{"Removed from Favorites".into()},
                                        json!({"action":"favorite_games","keys":uris,"enabled":enabled}),Some(keys.clone()),None);
                                    return true;
                                },
                                _=>{}

                            }
                            action=None;
                        }
                        _=>{}
                    }
                }
                self.collection_edit=Some(EditMode::Select{keys,action});
            }
            EditMode::Confirm{title,notice,command,started,mut accepted,back,rack}=>{
                if pressed&&accepted.is_none() {
                    if code==97||code==110 {
                        self.collection_edit=back.map(|keys|EditMode::Select{keys,action:None});return true;
                    }
                    if code==96{accepted=Some(Instant::now());}
                }
                self.collection_edit=Some(EditMode::Confirm{title,notice,command,started,accepted,back,rack});
            }
            EditMode::MoveGame{rack,id,keys,picked,original,from,initial_gap,mut to,started}=>{
                if pressed {
                    let room=keys.len()-picked.len();
                    match code {
                        21|22=>{
                            let next=if code==21{to.saturating_sub(1)}else{(to+1).min(room)};
                            if next!=to {
                                to=next;
                                self.live_order(rack,&keys,&picked,&original,to,true);
                            }
                        }
                        97|110=>{
                            // Back as it was, nothing saved.
                            self.cart_render.invalidate_shelf(rack);
                            let moves=self.shelves[rack].update_carts_animated(original);
                            self.rekey_rack_visuals(rack,&moves);
                            self.shelves[rack].select(from);
                            self.collection_edit=Some(EditMode::Select{keys:Vec::new(),action:None});
                            return true;
                        }
                        96=>{
                            // The group's middle cart comes to the centre,
                            // the others around it (beta20).
                            if picked.len()>2 {self.shelves[rack].glide(((picked.len()-1)/2) as i32);}
                            let order=crate::collection_editing::move_group(&keys,&picked,to);
                            if order!=keys {
                                self.open_organizer(json!({"page":"native_edit","notice":"Custom order saved",
                                    "command":{"action":"order_games","id":id,"keys":order}}));
                            }
                            self.collection_edit=Some(EditMode::Select{keys:Vec::new(),action:None});
                            return true;
                        }
                        _=>{}
                    }
                }
                self.collection_edit=Some(EditMode::MoveGame{rack,id,keys,picked,original,from,initial_gap,to,started});
            }
        }
        true
    }
    pub(super) fn collection_edit_touch(&mut self,action:u8,x:f32,y:f32,ms:i64)->bool {
        let Some(mode)=&self.collection_edit else{return false;};
        if !self.settings.touchscreen{return true;}
        // The edit mode on the carousel, all by finger (beta17.1).
        if matches!(mode,EditMode::Select{action:None,..}|EditMode::MoveGame{..}) {
            self.live_edit_touch(action,x*out_w() as f32,y*OUT_H as f32,ms);
            return true;
        }
        if action!=2{return true;}
        let key=if y>0.79 {
            match mode {
                // The buttons' row: Done, Hide, Move, Actions (beta17).
                EditMode::Select{action:None,..}=>if x<0.25{97}else if x<0.5{100}else if x<0.75{96}else{108},
                _=>if x<0.33{97}else if x>0.66{96}else{22},
            }
        }else{
            match mode {
                EditMode::Confirm{..}=>if x<0.5{97}else{96},
                // A tap on the cart in the middle marks it.
                EditMode::Select{action:None,..}=>if x<0.33{21}else if x>0.66{22}else{109},
                _=>if x<0.33{21}else if x>0.66{22}else{96},
            }
        };
        let key=crate::controls::menu_action(key,self.controls.menu_swap_ab);
        self.collection_edit_key(key,true);
        self.collection_edit_key(key,false);
        true
    }
    /// A finger in the edit mode, as smooth as on the carousel (beta18):
    /// sliding carries the carts under it and lets them run on; moving,
    /// the carts around the moved ones slide under the finger and make way
    /// as it passes half a place. A tap marks the cart under it (or, moving,
    /// puts them there; on them, drops them); the buttons answer where
    /// they are drawn.
    fn live_edit_touch(&mut self,action:u8,x:f32,y:f32,ms:i64) {
        let rack=self.active;
        let moving=matches!(self.collection_edit,Some(EditMode::MoveGame{..}));
        match action {
            0=>{
                let caught=!moving && self.shelves[rack].is_scrolling();
                if !moving {self.shelves[rack].grab();}
                self.settle_edit_move();
                let mut samples=std::collections::VecDeque::with_capacity(16);
                samples.push_back((ms,x));
                self.edit_touch=Some(EditTouch{start:(x,y),last_x:x,dragging:false,caught,samples});
            }
            1=>{
                let Some(mut t)=self.edit_touch.take() else{return};
                if t.samples.len()==16 {t.samples.pop_front();}
                t.samples.push_back((ms,x));
                if !t.dragging && (x-t.start.0).hypot(y-t.start.1)>14.0 && y<386.0-10.0 {
                    t.dragging=true;
                    // From where the finger set down: the carts stay under it.
                    t.last_x=t.start.0;
                }
                if t.dragging {
                    let dx=x-t.last_x;
                    t.last_x=x;
                    if moving {self.edit_move_drag(dx);}
                    else {self.shelves[rack].drag_by(dx);}
                    self.last_cart_navigation=Instant::now();
                }
                self.edit_touch=Some(t);
            }
            2=>{
                let Some(t)=self.edit_touch.take() else{return};
                if t.dragging {
                    if moving {self.settle_edit_move();}
                    else {
                        self.shelves[rack].let_go(super::touch::speed_of(&t.samples,ms));
                        self.last_cart_navigation=Instant::now();
                    }
                } else {
                    if !moving {self.shelves[rack].let_go(0.0);}
                    if !t.caught {self.live_edit_tap(t.start.0,t.start.1);}
                }
            }
            _=>{
                self.edit_touch=None;
                if moving {self.settle_edit_move();} else {self.shelves[rack].let_go(0.0);}
            }
        }
    }
    /// Moving by finger: the carts around slide with it; past half a place
    /// the moved games take the next one, at once (the slide hides it).
    fn edit_move_drag(&mut self,dx:f32) {
        let step=self.shelves[self.active].slot_spacing().max(40.0);
        self.edit_move_dx-=dx;
        loop {
            if self.edit_move_dx<=-step/2.0 {
                if self.edit_move_by(1) {self.edit_move_dx+=step;}
                else {self.edit_move_dx=self.edit_move_dx.max(-step*0.3);break;}
            } else if self.edit_move_dx>=step/2.0 {
                if self.edit_move_by(-1) {self.edit_move_dx-=step;}
                else {self.edit_move_dx=self.edit_move_dx.min(step*0.3);break;}
            } else {break;}
        }
    }
    fn edit_move_by(&mut self,by:i32)->bool {
        let Some(EditMode::MoveGame{rack,keys,picked,original,to,..})=self.collection_edit.as_ref() else {return false};
        let (rack,keys,picked,original,mut to)=(*rack,keys.clone(),picked.clone(),original.clone(),*to);
        let room=keys.len()-picked.len();
        let next=(to as i32+by).clamp(0,room as i32) as usize;
        if next==to {return false;}
        to=next;
        self.live_order(rack,&keys,&picked,&original,to,false);
        if let Some(EditMode::MoveGame{to:t,..})=self.collection_edit.as_mut() {*t=to;}
        true
    }
    /// The carts around come back to their places, eased.
    fn settle_edit_move(&mut self) {
        if self.edit_move_dx!=0.0 {
            self.edit_move_settle=Some((self.edit_move_dx,Instant::now()));
            self.edit_move_dx=0.0;
        }
    }
    /// How far the carts around the moved ones sit from their places now.
    pub(super) fn edit_move_offset(&self)->f32 {
        if !matches!(self.collection_edit,Some(EditMode::MoveGame{..})) {return 0.0;}
        let settling=self.edit_move_settle.map_or(0.0,|(from,at)|{
            let t=(at.elapsed().as_secs_f32()/0.18).min(1.0);
            from*(1.0-t)*(1.0-t)
        });
        self.edit_move_dx+settling
    }
    fn edit_step(&mut self,code:i32) {
        self.collection_edit_key(code,true);
        self.collection_edit_key(code,false);
    }
    fn live_edit_tap(&mut self,x:f32,y:f32) {
        // The buttons' row, each button where it is drawn.
        if y>=386.0-10.0 {
            let Some(f)=&self.collection_edit_faces else{return};
            let gap=LEGEND_GAP;
            let total=f.footer.iter().map(|(_,w)|w.saturating_sub(HINT_EDGE) as f32).sum::<f32>()
                +gap*f.footer.len().saturating_sub(1) as f32;
            let scale=((out_w() as f32-24.0)/total.max(1.0)).min(1.0);
            let mut left=((out_w() as f32-total*scale)/2.0).round();
            let mut hit=None;
            for (&(_,w),&key) in f.footer.iter().zip(f.footer_keys.iter()) {
                let width=w.saturating_sub(HINT_EDGE) as f32*scale;
                if x>=left-gap*scale/2.0 && x<=left+width+gap*scale/2.0 {
                    hit=Some(match key {
                        "B"=>97,"A"=>96,"Y"=>100,"START"=>108,"SELECT"=>109,
                        _=>if x<left+width/2.0 {21} else {22},
                    });
                }
                left+=width+gap*scale;
            }
            if let Some(code)=hit {
                // The keys as pressed: B and A as the player has them.
                let code=crate::controls::menu_action(code,self.controls.menu_swap_ab);
                self.edit_step(code);
            }
            return;
        }
        let Some(slot)=self.shelves[self.active].cart_under(x,y) else{return};
        if matches!(self.collection_edit,Some(EditMode::MoveGame{..})) {
            if slot==0 {
                self.edit_step(crate::controls::menu_action(96,self.controls.menu_swap_ab));
            } else {
                let code=if slot<0{21}else{22};
                for _ in 0..slot.unsigned_abs() {self.edit_step(code);}
            }
            return;
        }
        let shelf=&self.shelves[self.active];
        let Some(cart)=shelf.cart_at_offset(slot).and_then(|i|shelf.carts.get(i)) else{return};
        let key=crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy());
        let rom=cart.rom.clone();
        let mut fx=None;
        if let Some(EditMode::Select{keys,action:None})=self.collection_edit.as_mut() {
            if let Some(i)=keys.iter().position(|k|*k==key){keys.remove(i);fx=Some(slot_ui::CartFx::Lower);}
            else if keys.len()<4096{keys.push(key);fx=Some(slot_ui::CartFx::Raise);}
        }
        if let Some(fx)=fx {self.shelves[self.active].play(&rom,fx);}
    }
    pub(super) fn tick_collection_edit(&mut self) {
        if self.game.is_some()||self.inserted||self.lid_covered {
            self.collection_edit=None;
        }
        // Out of the edit mode, by any way: hidden games go again.
        if self.collection_edit.is_none() && self.collection_picker.is_none()
            && SHOW_HIDDEN.load(Ordering::Acquire) {
            self.set_edit_ghosts(false);
        }
        // A change being written (Y, a new order): the edit mode stays.
        if self.external_pending {return;}
        if self.collection_edit.as_ref().is_some_and(|m|matches!(m,EditMode::Confirm{accepted:Some(at),..} if at.elapsed()>=Duration::from_millis(300))) {
            if let Some(EditMode::Confirm{command,notice,..})=self.collection_edit.take(){
                self.open_organizer(json!({"page":"native_edit","command":command,"notice":notice}));
            }
            return;
        }
        let Some(mode)=self.collection_edit.as_ref()else{return;};
        let in_collection=self.active>=COLLECTION_BASE;
        let (title,action_text,legend): (String,Option<String>,Vec<(&'static str,&'static str)>) = match mode {
            EditMode::Select{keys,action:None}=>{
                let shelf=&self.shelves[self.active];
                let current_ghost=shelf.carts.get(shelf.index).is_some_and(|c|self.ghosts.contains(&c.rom));
                let hide=if keys.is_empty() && current_ghost {"Show"} else {"Hide"};
                let mut legend=vec![("B","Done"),("SELECT","Mark")];
                if in_collection {legend.push(("A","Move"));}
                legend.push(("Y",hide));
                legend.push(("START","Actions"));
                (if keys.is_empty(){"EDIT".into()}else{format!("{} SELECTED",games(keys.len()))},None,legend)
            }
            EditMode::Select{keys,action:Some(a)}=>(format!("{} SELECTED",games(keys.len())),Some(action_name(*a,keys.len())),vec![("B","Back"),("SWAP","Change"),("A","Confirm")]),
            EditMode::Confirm{title,..}=>(title.clone(),None,vec![("B","Keep"),("A","Confirm")]),
            EditMode::MoveGame{picked,..}=>(action_name(3,picked.len()),None,vec![("B","Cancel"),("SWAP","Move"),("A","Drop")]),
        };
        let light=if matches!(mode,EditMode::Select{action:None,..}|EditMode::MoveGame{..}) {
            self.shelf_ink().is_some()
        }else{menu_style::ink_map().is_some()};
        let swap=self.controls.menu_swap_ab;
        let footer_key=format!("{swap}:{light}:{legend:?}");
        if self.collection_edit_faces.is_none(){
            let f=pill(&title,light);
            let tex=self.gpu.create_face(&f);
            self.collection_edit_faces=Some(EditFaces{title:(format!("{light}:{title}"),(tex,f.w,f.h)),action_face:None,footer:Vec::new(),footer_keys:Vec::new(),footer_key:String::new(),footer_pool:Vec::new(),
                title_prev:None,title_spare:None,footer_prev:Vec::new(),footer_prev_at:None,footer_spare:Vec::new()});
        }
        if let Some(f)=self.collection_edit_faces.as_mut(){
            let key=format!("{light}:{title}");
            if f.title.0!=key {
                // The new title on the spare texture, the old one fading.
                let face=pill(&title,light);
                let tex=match f.title_spare.take() {
                    Some(tex)=>{self.gpu.update_face(tex,&face);tex}
                    None=>self.gpu.create_face(&face),
                };
                let old=f.title.1;
                f.title_spare=Some(old.0);
                f.title_prev=Some((old,Instant::now()));
                f.title=(key,(tex,face.w,face.h));
            }
            if let Some(text)=action_text {
                if let Some(slot)=f.action_face.as_mut(){update_pill(&mut self.gpu,slot,text,light);}
                else{
                    let face=pill(&text,light);
                    f.action_face=Some((format!("{light}:{text}"),(self.gpu.create_face(&face),face.w,face.h)));
                }
            }
            if f.footer_key!=footer_key {
                // The old buttons keep their textures while they fade; the
                // new ones are drawn on the spare set.
                let had=!f.footer.is_empty();
                std::mem::swap(&mut f.footer_pool,&mut f.footer_spare);
                f.footer_prev=std::mem::take(&mut f.footer);
                f.footer_prev_at=had.then(Instant::now);
                f.footer_keys.clear();
                let mut faces:Vec<(&'static str,slot_ui::UndoFace)>=legend.iter()
                    .map(|&(key,label)|(key,collection_hint_face(key,label,swap,light))).collect();
                // A narrow screen drops the obvious B, then A, never the gaps.
                for dropped in ["B","A"] {
                    let total=faces.iter().map(|(_,f)|f.w.saturating_sub(HINT_EDGE) as f32).sum::<f32>()
                        +LEGEND_GAP*faces.len().saturating_sub(1) as f32;
                    if total<=out_w() as f32-16.0 {break;}
                    faces.retain(|(key,_)|*key!=dropped);
                }
                for (i,(key,face)) in faces.into_iter().enumerate() {
                    f.footer_keys.push(key);
                    let tex=if let Some(&tex)=f.footer_pool.get(i) {
                        self.gpu.update_face(tex,&face);tex
                    }else{let tex=self.gpu.create_face(&face);f.footer_pool.push(tex);tex};
                    f.footer.push((tex,face.w));
                }
                f.footer_key=footer_key;
            }
        }
    }
    /// The edit mode's carts: every cart on screen sways softly, as in slot.
    /// original; moved games shake as held (beta17).
    pub(super) fn collection_edit_turns(&self)->Vec<(usize,f32)> {
        let shelf=&self.shelves[self.active];
        let time=self.born.elapsed().as_millis() as u64;
        match self.collection_edit.as_ref() {
            // Nothing marked: every cart sways, lightly, to say it is the
            // edit mode; once some are marked, only they sway (beta18).
            Some(EditMode::Select{keys,action:None}) if keys.is_empty()=>shelf.on_screen().into_iter()
                .map(|i|(i,0.5*crate::collection_editing::soft_jiggle(time,i as f32*0.17).to_radians())).collect(),
            Some(EditMode::Select{keys,action:None})=>shelf.on_screen().into_iter().filter(|&i|shelf.carts.get(i).is_some_and(|cart|
                    keys.contains(&crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy()))))
                .map(|i|(i,crate::collection_editing::soft_jiggle(time,i as f32*0.17).to_radians())).collect(),
            Some(EditMode::MoveGame{picked,started,..})=>{
                let held=crate::collection_editing::hold_jiggle(started.elapsed().as_millis() as u64+crate::collection_editing::JIGGLE_DELAY_MS+120);
                shelf.on_screen().into_iter().filter_map(|i|{
                    let cart=shelf.carts.get(i)?;
                    let key=crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy());
                    picked.contains(&key).then(||(i,held.to_radians()))
                }).collect()
            }
            _=>Vec::new(),
        }
    }
    /// The marked games (and moved ones) a little raised.
    pub(super) fn collection_edit_raised(&self)->Vec<usize> {
        let shelf=&self.shelves[self.active];
        let keys=match self.collection_edit.as_ref() {
            Some(EditMode::Select{keys,action:None})=>keys,
            Some(EditMode::MoveGame{picked,..})=>picked,
            _=>return Vec::new(),
        };
        if keys.is_empty(){return Vec::new();}
        shelf.on_screen().into_iter().filter(|&i|shelf.carts.get(i).is_some_and(|cart|
            keys.contains(&crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy())))).collect()
    }
    /// The moved games after the first, fanned behind it.
    pub(super) fn collection_edit_fan_count(&self)->usize {
        match self.collection_edit.as_ref() {
            Some(EditMode::MoveGame{picked,..})=>picked.len().saturating_sub(1),
            _=>0,
        }
    }
    /// Hidden games shown while editing: see-through.
    pub(super) fn collection_edit_ghosts(&self)->Vec<usize> {
        if self.ghosts.is_empty() || self.collection_edit.is_none() {return Vec::new();}
        let shelf=&self.shelves[self.active];
        shelf.on_screen().into_iter().filter(|&i|shelf.carts.get(i).is_some_and(|c|self.ghosts.contains(&c.rom))).collect()
    }
    /// Same fanned-cartridge material, shadows and side rotations as
    /// Shelves. A bounded preview: no extra face uploads every frame.
    pub(super) fn draw_selection_fan(&self,cx:f32,cy:f32,max_w:f32,max_h:f32,alpha:f32,spread:f32,out:&mut Vec<Draw>) {
        let cards:Vec<_>=self.collection_edit_fan.iter().filter_map(|&(rack,i)|{
            let shelf=self.shelves.get(rack)?;
            let cart=shelf.carts.get(i)?;
            let tex=shelf.face(i).or_else(||shelf.silhouette(i))?;
            let (w,h)=slot_ui::shelf_box_for(cart);
            let shadow=shelf.face(i).and_then(|_|self.cached_cart_shadow(cart));
            Some((tex,w/h,shadow))
        }).collect();
        let n=cards.len();
        if n==0{return;}
        let max_aspect=cards.iter().map(|c|c.1).fold(1.0f32,f32::max);
        let ch=max_h.min(max_w/(max_aspect*(1.0+0.28*(n.saturating_sub(1)) as f32)));
        // Front card is the last one drawn, with neighbours to either side.
        let mut order:Vec<usize>=(0..n).collect();
        let middle=(n-1) as f32/2.0;
        order.sort_by(|&a,&b|((b as f32-middle).abs()).total_cmp(&(a as f32-middle).abs()));
        for i in order {
            let (tex,aspect,shadow)=cards[i];
            let side=i as f32-middle;
            let turn=side*0.17*spread;
            let h=ch*(1.0-0.045*side.abs());
            let w=h*aspect;
            let x=cx+side*ch*max_aspect*0.28*spread-w/2.0;
            let y=cy+side.abs()*ch*0.065-h/2.0;
            if let Some(shadow)=shadow{out.push(shadow.draw_turned(x,y,w,h,alpha,turn));}
            out.push(Draw::Turned{x,y,w,h,tex,alpha,turn});
        }
    }
    /// Over the carousel, the title sits clear of the selected cartridge:
    /// halfway between the status line and the cartridge's top, never on it.
    fn edit_title_y(&self,h:f32)->f32 {
        const STATUS:f32=26.0;
        // The shelf's tallest cart at rest, not the selected one as drawn:
        // the title stays put while the carts scroll under it (beta16).
        // Marked carts rise: the title clears them too (beta17.1, a Game
        // Gear's top met it), up to the screen's top edge.
        let top=self.shelves[self.active].rest_top().unwrap_or(80.0)-slot_ui::EDIT_RAISE;
        let room=top-STATUS;
        if room>=h+8.0 {STATUS+room/2.0} else {(top-h/2.0-4.0).max(h/2.0+1.0)}
    }
    pub(super) fn draw_collection_edit(&self,out:&mut Vec<Draw>) {
        let (Some(mode),Some(f))=(&self.collection_edit,&self.collection_edit_faces) else{return;};
        let w=out_w() as f32;let h=OUT_H as f32;
        let t=slot_ui::ease((self.collection_edit_started.elapsed().as_secs_f32()/0.28).clamp(0.0,1.0));
        out.push(Draw::Ink(None));
        match mode {
            EditMode::Select{action:Some(_),..}=>{
                out.push(Draw::Rect{x:0.0,y:0.0,w,h,colour:menu_style::menu_ground()});
                // Between the title and the action, a clear margin to each,
                // tall carts (NES) included with their tilt (beta17).
                self.draw_selection_fan(w/2.0,h*0.404,w*0.68,h*0.38,t,t,out);
                if let Some((_,face))=&f.action_face {draw_text(out,*face,h*0.70,t);}
            }
            EditMode::Confirm{started,accepted,rack,back,..}=>{
                let t=(started.elapsed().as_secs_f32()/0.36).clamp(0.0,1.0);
                let exit=accepted.map_or(0.0,|at|(at.elapsed().as_secs_f32()/0.30).clamp(0.0,1.0));
                out.push(Draw::Rect{x:0.0,y:0.0,w,h,colour:menu_style::menu_ground()});
                if let Some(rack)=rack {
                    let cards=self.showcase_carts(*rack);
                    for (i,(tex,aspect,shadow,_)) in cards.iter().enumerate().rev(){
                        let side=if i==0{0.0}else if i==1{-1.0}else{1.0};
                        let ch=h*0.30;let cw=(ch*aspect).min(w*0.36);
                        let x=w/2.0+side*cw*0.32-cw/2.0;let y=h*(0.44-0.45*exit)-ch/2.0;
                        if let Some(shadow)=shadow {out.push(shadow.draw_turned(x,y,cw,ch,1.0-exit,side*0.17));}
                        out.push(Draw::Turned{x,y,w:cw,h:ch,tex:*tex,alpha:1.0-exit,turn:side*0.17});
                    }
                }else if back.is_some() && !self.collection_edit_fan.is_empty() {
                    self.draw_selection_fan(w/2.0,h*(0.43-0.5*exit),w*0.68,h*0.40,t*(1.0-exit),t,out);
                }else{
                    self.shelves[self.active].draw_selected_centred(w/2.0,h*(0.43-0.5*exit),w*0.48,h*0.39,t,1.0-exit,out);
                }
            }
            _=>{}
        }
        let carousel=matches!(mode,EditMode::Select{action:None,..}|EditMode::MoveGame{..});
        let title_y=|face:Face| if carousel {self.edit_title_y(face.2 as f32)} else {52.0};
        // The old title and buttons fade out as the new ones fade in.
        let swap=|at:Option<Instant>| at.map_or(1.0,|at|slot_ui::ease((at.elapsed().as_secs_f32()/SWAP_S).clamp(0.0,1.0)));
        let u=swap(f.title_prev.map(|(_,at)|at));
        if let Some((old,_))=f.title_prev.filter(|_|u<1.0) {draw_text(out,old,title_y(old),t*(1.0-u));}
        draw_text(out,f.title.1,title_y(f.title.1),t*u);
        // A message takes the buttons' place while it shows (beta16.1).
        let hints=self.shelf_toast.as_ref().map_or(1.0,|(_,long,at)|
            slot_ui::shelf_feedback_mix(at.elapsed().as_millis() as u64,if *long {3500}else{2000}).0);
        let v=swap(f.footer_prev_at);
        if v<1.0 {draw_collection_hints(&f.footer_prev,t*hints*(1.0-v),out);}
        draw_collection_hints(&f.footer,t*hints*v,out);
        out.push(Draw::Ink(None));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reorder_moves_only_the_lifted_item(){
        assert_eq!(move_order(&["a","b","c","d"],1,3),vec!["a","c","d","b"]);
        assert_eq!(move_order(&["a","b","c"],2,0),vec!["c","a","b"]);
    }
}

/// A finger in the edit mode.
pub(super) struct EditTouch {
    start:(f32,f32),
    last_x:f32,
    dragging:bool,
    /// It stopped a running carousel: letting go is no tap.
    caught:bool,
    samples:std::collections::VecDeque<(i64,f32)>,
}
