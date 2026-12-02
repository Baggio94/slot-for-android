//! Shared native editing session for selections, metadata confirmations and ordering.
//! Never deletes ROMs, artwork or save data. Writes run through the organizer worker.
use super::*;
use serde_json::{json,Value};

type Face=(slot_gfx::TexId,u32,u32);

pub(super) enum EditMode {
    Select{keys:Vec<String>,action:Option<usize>},
    Confirm{title:String,notice:String,command:Value,started:Instant,accepted:Option<Instant>,
        back:Option<Vec<String>>,rack:Option<usize>},
    MoveGame{rack:usize,id:String,keys:Vec<String>,from:usize,to:usize},
    MoveCollection{id:String,ids:Vec<String>,from:usize,to:usize},
}

pub(super) struct EditFaces {
    title:(String,Face),
    footer:Vec<(slot_gfx::TexId,u32)>,
    footer_key:String,
    footer_pool:Vec<slot_gfx::TexId>,
}
fn update_face(gpu:&mut Compositor,slot:&mut (String,Face),text:String) {
    if slot.0==text{return;}
    let f=quick_value_face(&text,true);
    gpu.update_face(slot.1.0,&f);
    *slot=(text,(slot.1.0,f.w,f.h));
}
pub(super) fn draw_collection_hints(hints:&[(slot_gfx::TexId,u32)],alpha:f32,out:&mut Vec<Draw>) {
    let gap=18.0;
    let total=hints.iter().map(|(_,w)|w.saturating_sub(HINT_EDGE) as f32).sum::<f32>()
        +gap*hints.len().saturating_sub(1) as f32;
    let scale=((out_w() as f32-24.0)/total.max(1.0)).min(1.0);
    let mut x=(out_w() as f32-total*scale)/2.0;
    for &(tex,w) in hints {
        let h=HINT_H as f32*scale;
        out.push(Draw::Tex{x,y:427.0+(HINT_H as f32-h)/2.0,w:w as f32*scale,h,tex,alpha});
        x+=(w.saturating_sub(HINT_EDGE) as f32+gap)*scale;
    }
}

fn draw_text(out:&mut Vec<Draw>,face:Face,y:f32) {
    let (tex,w,h)=face;
    let k=(out_w() as f32*0.92/w.max(1) as f32).min(1.0);
    let (w,h)=(w as f32*k,h as f32*k);
    out.push(Draw::Tex{x:(out_w() as f32-w)/2.0,y:y-h/2.0,w,h,tex,alpha:1.0});
}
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
        self.shelves[self.active].release_hold();
        self.cancel_shelves_triggers();
        self.collection_edit=Some(EditMode::Select{keys:vec![key],action:None});
    }
    fn edit_confirm(&mut self,title:&str,notice:String,command:Value,back:Option<Vec<String>>,rack:Option<usize>) {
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
    fn begin_move_game(&mut self) {
        let rack=self.active;
        let Some(c)=rack.checked_sub(COLLECTION_BASE).and_then(|s|self.organization.collection(s))else{return;};
        let shelf=&self.shelves[rack];
        if shelf.carts.len()<2{return;}
        let keys=shelf.carts.iter().map(|cart|crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy())).collect();
        self.collection_edit=Some(EditMode::MoveGame{rack,id:c.id.clone(),keys,from:shelf.index,to:shelf.index});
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
                        (None,108) if !keys.is_empty()=>action=Some(0),
                        (None,97|109|110)=>{self.shelves[self.active].release_hold();return true;}
                        (Some(_),97|109|110)=>action=None,
                        (Some(a),21|19)=>action=Some((a+3)%4),
                        (Some(a),22|20)=>action=Some((a+1)%4),
                        (Some(a),96)=>{
                            match a {
                                0=>if let Some(uri)=self.selected_rom_uri(){
                                    self.open_collection_picker_many(uri,keys.clone(),true);
                                    if self.collection_picker.is_some(){return true;}
                                },
                                1=>{self.confirm_remove_current(keys.clone(),Some(keys.clone()));if self.collection_edit.is_some(){return true;}},
                                2=>{self.edit_confirm("HIDE GAMES",format!("{} games hidden",keys.len()),
                                    json!({"action":"hide_game","keys":keys}),Some(keys.clone()),None);return true;}
                                _=>{self.begin_move_game();if self.collection_edit.is_some(){return true;}}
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
            EditMode::MoveGame{rack,id,keys,from,mut to}=>{
                if pressed {
                    match code {
                        21=>to=to.saturating_sub(1),22=>to=(to+1).min(keys.len()-1),
                        97|110=>{self.shelves[rack].select(from);return true;}
                        96=>{
                            let order=move_order(&keys,from,to);
                            self.open_organizer(json!({"page":"native_edit","notice":"Custom order saved",
                                "command":{"action":"order_games","id":id,"keys":order}}));return true;
                        }
                        _=>{}
                    }
                    self.shelves[rack].select(to);
                }
                self.collection_edit=Some(EditMode::MoveGame{rack,id,keys,from,to});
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
        let key=if y>0.88 {
            if x<0.33{97}else if x>0.66{108}else{96}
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
        let (title,legend): (String,&[(&str,&str)]) = match mode {
            EditMode::Select{keys,action:None}=>(format!("{} GAMES SELECTED",keys.len()),&[("B","BACK"),("A","SELECT"),("START","ACTIONS")]),
            EditMode::Select{action:Some(a),..}=>(["ADD TO COLLECTION","REMOVE FROM COLLECTION","HIDE GAMES","MOVE GAME"][*a].into(),&[("B","BACK"),("SWAP","CHANGE"),("A","CONFIRM")]),
            EditMode::Confirm{title,..}=>(title.clone(),&[("B","KEEP"),("A","CONFIRM")]),
            EditMode::MoveGame{to,keys,..}=>(format!("MOVE GAME   {} / {}",to+1,keys.len()),&[("B","CANCEL"),("SWAP","MOVE"),("A","DROP")]),
            EditMode::MoveCollection{to,ids,..}=>(format!("MOVE COLLECTION   {} / {}",to+1,ids.len()),&[("B","CANCEL"),("SWAP","MOVE"),("A","DROP")]),
        };
        let swap=self.controls.menu_swap_ab;
        let footer_key=format!("{swap}:{legend:?}");
        if self.collection_edit_faces.is_none(){
            let f=quick_value_face(&title,true);
            let tex=self.gpu.create_face(&f);
            self.collection_edit_faces=Some(EditFaces{title:(title.clone(),(tex,f.w,f.h)),footer:Vec::new(),footer_key:String::new(),footer_pool:Vec::new()});
        }
        if let Some(f)=self.collection_edit_faces.as_mut(){
            update_face(&mut self.gpu,&mut f.title,title);
            if f.footer_key!=footer_key {
                f.footer.clear();
                for (i,&(key,label)) in legend.iter().enumerate() {
                    let face=hint_face(crate::controls::menu_keycap(key,swap),label);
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
            Some(EditMode::Select{keys,..})=>shelf.on_screen().into_iter().filter_map(|i|{
                let cart=shelf.carts.get(i)?;
                let key=crate::organizer::game_id(cart.platform,&cart.rom.to_string_lossy());
                keys.contains(&key).then(||(i,crate::collection_editing::soft_jiggle(time,i as f32*0.17).to_radians()))
            }).collect(),
            _=>Vec::new(),
        }
    }
    pub(super) fn draw_collection_edit(&self,out:&mut Vec<Draw>) {
        let (Some(mode),Some(f))=(&self.collection_edit,&self.collection_edit_faces) else{return;};
        let w=out_w() as f32;let h=OUT_H as f32;
        if let EditMode::Confirm{started,accepted,rack,..}=mode {
            let t=(started.elapsed().as_secs_f32()/0.36).clamp(0.0,1.0);
            let exit=accepted.map_or(0.0,|at|(at.elapsed().as_secs_f32()/0.30).clamp(0.0,1.0));
            out.push(Draw::Ink(None));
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
            }else{
                self.shelves[self.active].draw_selected_centred(w/2.0,h*(0.43-0.5*exit),w*0.48,h*0.39,t,1.0-exit,out);
            }
        }
        let ground=menu_style::menu_ground();
        out.push(Draw::Ink(None));
        out.push(Draw::Rect{x:0.0,y:0.0,w,h:h*0.14,colour:ground});
        out.push(Draw::Rect{x:0.0,y:h*0.89,w,h:h*0.11,colour:ground});
        out.push(Draw::Ink(menu_style::ink_map()));
        draw_text(out,f.title.1,h*0.07);
        draw_collection_hints(&f.footer,1.0,out);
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
