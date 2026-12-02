//! Shared native editing session for selections, metadata confirmations and ordering.
//! Never deletes ROMs, artwork or save data. Writes run through the organizer worker.
use super::*;
use serde_json::{json,Value};

type Face=(slot_gfx::TexId,u32,u32);

pub(super) enum EditMode {
    Select{keys:Vec<String>,action:Option<usize>},
    Confirm{title:String,notice:String,command:Value,started:Instant,accepted:Option<Instant>,
        back:Option<Vec<String>>,rack:Option<usize>},
    MoveGame{rack:usize,id:String,keys:Vec<String>,picked:Vec<String>,from:usize,initial_gap:usize,to:usize},
    MoveCollection{id:String,ids:Vec<String>,from:usize,to:usize},
}

pub(super) struct EditFaces {
    title:(String,Face),
    action_face:Option<(String,Face)>,
    footer:Vec<(slot_gfx::TexId,u32)>,
    footer_key:String,
    footer_pool:Vec<slot_gfx::TexId>,
}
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
pub(super) fn draw_collection_hints(hints:&[(slot_gfx::TexId,u32)],alpha:f32,out:&mut Vec<Draw>) {
    if hints.len()==3 {
        let widths=std::array::from_fn(|i|hints[i].1.saturating_sub(HINT_EDGE));
        for (&(tex,w),(x,scale)) in hints.iter().zip(crate::core_legend::positions(widths)) {
            let h=HINT_H as f32*scale;
            out.push(Draw::Tex{x:x.round(),y:386.0+(HINT_H as f32-h)/2.0,w:w as f32*scale,h,tex,alpha});
        }
        return;
    }
    let gap=18.0;
    let total=hints.iter().map(|(_,w)|w.saturating_sub(HINT_EDGE) as f32).sum::<f32>()
        +gap*hints.len().saturating_sub(1) as f32;
    let scale=((out_w() as f32-24.0)/total.max(1.0)).min(1.0);
    let mut x=(out_w() as f32-total*scale)/2.0;
    for &(tex,w) in hints {
        let h=HINT_H as f32*scale;
        out.push(Draw::Tex{x,y:386.0+(HINT_H as f32-h)/2.0,w:w as f32*scale,h,tex,alpha});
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
    fn current_edit_key(&self)->Option<String> {
        let uri=self.selected_rom_uri()?;
        if self.selected_test_cart() || core_selection::is_splore(&uri) {return None;}
        Some(crate::organizer::game_id(self.current_cart_platform(),&uri))
    }
    pub(super) fn begin_collection_selection(&mut self,key:String) {
        if self.current_edit_key().as_deref()!=Some(key.as_str()){return;}
        self.shelves[self.active].release_hold();
        self.cancel_shelves_triggers();
        self.collection_edit_fan.clear();
        self.collection_edit_started=Instant::now();
        self.collection_edit=Some(EditMode::Select{keys:vec![key],action:None});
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
        let shelf=&self.shelves[rack];
        let keys:Vec<_>=shelf.carts.iter().map(|cart|crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy())).collect();
        if picked.is_empty() || picked.len()>=keys.len() || !picked.iter().all(|k|keys.contains(k)){return;}
        let initial_gap=keys.iter().take_while(|k|!picked.contains(k)).count();
        self.collection_edit=Some(EditMode::MoveGame{rack,id:c.id.clone(),keys,picked,from:shelf.index,initial_gap,to:initial_gap});
    }
    pub(super) fn begin_move_collection(&mut self,rack:usize) {
        let Some(c)=rack.checked_sub(COLLECTION_BASE).and_then(|s|self.organization.collection(s))else{return;};
        let ids:Vec<_>=self.organization.visible_collections().map(|c|c.id.clone()).collect();
        let Some(from)=ids.iter().position(|id|id==&c.id)else{return;};
        if ids.len()>1 {self.collection_edit=Some(EditMode::MoveCollection{id:c.id.clone(),ids,from,to:from});}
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
                if action.is_none()&&matches!(code,19..=22|102..=105) {
                    self.edit_navigate(code,pressed);
                }else if pressed {
                    match (action,code) {
                        (None,96)=>{
                            if let Some(key)=self.current_edit_key() {
                                if let Some(i)=keys.iter().position(|k|k==&key){keys.remove(i);}
                                else if keys.len()<4096{keys.push(key);}
                            }
                        }
                        (None,108) if !keys.is_empty()=>{
                            self.shelves[self.active].release_hold();
                            let actions=self.available_actions(&keys);
                            if let Some(&first)=actions.first(){
                                self.collection_edit_fan=self.selection_positions(&keys).into_iter().take(5).collect();
                                self.collection_edit_started=Instant::now();
                                action=Some(first);
                            }
                        },
                        (None,97|109|110)=>{self.shelves[self.active].release_hold();return true;}
                        (Some(_),97|109|110)=>action=None,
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
            EditMode::MoveGame{rack,id,keys,picked,from,initial_gap,mut to}=>{
                if pressed {
                    match code {
                        21=>to=to.saturating_sub(1),22=>to=(to+1).min(keys.len()-picked.len()),
                        97|110=>{
                            self.shelves[rack].select(from);
                            self.collection_edit=Some(EditMode::Select{keys:picked,action:None});
                            return true;
                        }
                        96=>{
                            if to==initial_gap {self.shelves[rack].select(from);return true;}
                            let order=crate::collection_editing::move_group(&keys,&picked,to);
                            self.open_organizer(json!({"page":"native_edit","notice":"Custom order saved",
                                "command":{"action":"order_games","id":id,"keys":order}}));return true;
                        }
                        _=>{}
                    }
                }
                self.collection_edit=Some(EditMode::MoveGame{rack,id,keys,picked,from,initial_gap,to});
            }
            EditMode::MoveCollection{id,ids,from,mut to}=>{
                if pressed {
                    match code {
                        21=>to=to.saturating_sub(1),22=>to=(to+1).min(ids.len()-1),
                        97|110=>return true,
                        96=>{
                            self.open_organizer(json!({"page":"native_edit","notice":"Collection order saved",
                                "command":{"action":"order_collections","id":id,"keys":move_order(&ids,from,to)}}));return true;
                        }
                        _=>{}
                    }
                }
                self.collection_edit=Some(EditMode::MoveCollection{id,ids,from,to});
            }
        }
        true
    }
    pub(super) fn collection_edit_touch(&mut self,action:u8,x:f32,y:f32)->bool {
        let Some(mode)=&self.collection_edit else{return false;};
        if action!=2||!self.settings.touchscreen{return true;}
        let key=if y>0.79 {
            match mode {
                EditMode::Select{action:None,..}=>if x<0.33{97}else if x>0.66{108}else{96},
                _=>if x<0.33{97}else if x>0.66{96}else{22},
            }
        }else{
            match mode {
                EditMode::Confirm{..}=>if x<0.5{97}else{96},
                _=>if x<0.33{21}else if x>0.66{22}else{96},
            }
        };
        let key=crate::controls::menu_action(key,self.controls.menu_swap_ab);
        self.collection_edit_key(key,true);
        self.collection_edit_key(key,false);
        true
    }
    pub(super) fn tick_collection_edit(&mut self) {
        if self.game.is_some()||self.inserted||self.lid_covered||self.external_pending {
            self.collection_edit=None;return;
        }
        if self.collection_edit.as_ref().is_some_and(|m|matches!(m,EditMode::Confirm{accepted:Some(at),..} if at.elapsed()>=Duration::from_millis(300))) {
            if let Some(EditMode::Confirm{command,notice,..})=self.collection_edit.take(){
                self.open_organizer(json!({"page":"native_edit","command":command,"notice":notice}));
            }
            return;
        }
        let Some(mode)=self.collection_edit.as_ref()else{return;};
        let (title,action_text,legend): (String,Option<String>,&[(&str,&str)]) = match mode {
            EditMode::Select{keys,action:None}=>(format!("{} SELECTED",games(keys.len())),None,&[("B","Back"),("A","Select"),("START","Actions")]),
            EditMode::Select{keys,action:Some(a)}=>(format!("{} SELECTED",games(keys.len())),Some(action_name(*a,keys.len())),&[("B","Back"),("SWAP","Change"),("A","Confirm")]),
            EditMode::Confirm{title,..}=>(title.clone(),None,&[("B","Keep"),("A","Confirm")]),
            EditMode::MoveGame{to,keys,picked,..}=>(format!("{} SELECTED",games(picked.len())),Some(format!("{}   {} / {}",action_name(3,picked.len()),to+1,keys.len()-picked.len()+1)),&[("B","Cancel"),("SWAP","Move"),("A","Drop")]),
            EditMode::MoveCollection{to,ids,..}=>(format!("MOVE COLLECTION   {} / {}",to+1,ids.len()),None,&[("B","Cancel"),("SWAP","Move"),("A","Drop")]),
        };
        let light=if matches!(mode,EditMode::Select{action:None,..}|EditMode::MoveCollection{..}) {
            self.shelf_ink().is_some()
        }else{menu_style::ink_map().is_some()};
        let swap=self.controls.menu_swap_ab;
        let footer_key=format!("{swap}:{light}:{legend:?}");
        if self.collection_edit_faces.is_none(){
            let f=pill(&title,light);
            let tex=self.gpu.create_face(&f);
            self.collection_edit_faces=Some(EditFaces{title:(format!("{light}:{title}"),(tex,f.w,f.h)),action_face:None,footer:Vec::new(),footer_key:String::new(),footer_pool:Vec::new()});
        }
        if let Some(f)=self.collection_edit_faces.as_mut(){
            update_pill(&mut self.gpu,&mut f.title,title,light);
            if let Some(text)=action_text {
                if let Some(slot)=f.action_face.as_mut(){update_pill(&mut self.gpu,slot,text,light);}
                else{
                    let face=pill(&text,light);
                    f.action_face=Some((format!("{light}:{text}"),(self.gpu.create_face(&face),face.w,face.h)));
                }
            }
            if f.footer_key!=footer_key {
                f.footer.clear();
                for (i,&(key,label)) in legend.iter().enumerate() {
                    let face=collection_hint_face(key,label,swap,light);
                    let tex=if let Some(&tex)=f.footer_pool.get(i) {
                        self.gpu.update_face(tex,&face);tex
                    }else{let tex=self.gpu.create_face(&face);f.footer_pool.push(tex);tex};
                    f.footer.push((tex,face.w));
                }
                f.footer_key=footer_key;
            }
        }
    }
    pub(super) fn collection_edit_turns(&self)->Vec<(usize,f32)> {
        let shelf=&self.shelves[self.active];
        let time=self.born.elapsed().as_millis() as u64;
        match self.collection_edit.as_ref() {
            Some(EditMode::Select{keys,action:None})=>shelf.on_screen().into_iter().filter_map(|i|{
                let cart=shelf.carts.get(i)?;
                let key=crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy());
                keys.contains(&key).then(||(i,crate::collection_editing::soft_jiggle(time,i as f32*0.17).to_radians()))
            }).collect(),
            _=>Vec::new(),
        }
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
        let top=self.shelves[self.active].rest_top().unwrap_or(80.0);
        let room=top-STATUS;
        if room>=h+8.0 {STATUS+room/2.0} else {(top-h/2.0-4.0).max(h/2.0+2.0)}
    }
    pub(super) fn draw_collection_edit(&self,out:&mut Vec<Draw>) {
        let (Some(mode),Some(f))=(&self.collection_edit,&self.collection_edit_faces) else{return;};
        let w=out_w() as f32;let h=OUT_H as f32;
        let t=slot_ui::ease((self.collection_edit_started.elapsed().as_secs_f32()/0.28).clamp(0.0,1.0));
        out.push(Draw::Ink(None));
        match mode {
            EditMode::Select{action:Some(_),..}|EditMode::MoveGame{..}=>{
                out.push(Draw::Rect{x:0.0,y:0.0,w,h,colour:menu_style::menu_ground()});
                self.draw_selection_fan(w/2.0,h*0.39,w*0.68,h*0.48,t,t,out);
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
                    self.draw_selection_fan(w/2.0,h*(0.43-0.5*exit),w*0.68,h*0.45,t*(1.0-exit),t,out);
                }else{
                    self.shelves[self.active].draw_selected_centred(w/2.0,h*(0.43-0.5*exit),w*0.48,h*0.39,t,1.0-exit,out);
                }
            }
            _=>{}
        }
        let title_y=if matches!(mode,EditMode::Select{action:None,..}|EditMode::MoveCollection{..}) {
            self.edit_title_y(f.title.1.2 as f32)
        }else{52.0};
        draw_text(out,f.title.1,title_y,t);
        // A message takes the buttons' place while it shows (beta16.1).
        let hints=self.shelf_toast.as_ref().map_or(1.0,|(_,long,at)|
            slot_ui::shelf_feedback_mix(at.elapsed().as_millis() as u64,if *long {3500}else{2000}).0);
        draw_collection_hints(&f.footer,t*hints,out);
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
