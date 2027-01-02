//! Native collection destination picker. Metadata writes stay on Android's
//! worker, through the same organizer request and Slot Folder sync as before.
use super::*;
use crate::collection_editing::{self as edit, Choice};

type Face = (slot_gfx::TexId,u32,u32);

pub(super) struct CollectionPicker {
    uri: String,
    keys: Vec<String>,
    multi: bool,
    accepted: Option<Instant>,
    choices: Vec<Choice>,
    at: usize,
    opened: Instant,
    moved: Option<(Instant,i32)>,
    /// Chosen and written: after a pause, the page fades and the cart flies
    /// back to its place (slot. original's ADD_PAUSE and HOME, beta19).
    returning: Option<Instant>,
}

/// The pause in its collection, then the flight home (slot. original).
const ADD_PAUSE_S:f32=0.2;
const HOME_S:f32=0.36;
const OUT_S:f32=0.11;
fn ease_in_out(t:f32)->f32 { let t=t.clamp(0.0,1.0); if t<0.5 {4.0*t*t*t} else {1.0-(-2.0*t+2.0).powi(3)/2.0} }

pub(super) struct PickerFaces {
    title: Face,
    new: Face,
    plus: Face,
    empty: Face,
    legend: [Vec<(slot_gfx::TexId,u32)>;4],
}

fn ease(t:f32)->f32 { let t=t.clamp(0.0,1.0); 1.0-(1.0-t).powi(3) }
fn face(out:&mut Vec<Draw>, (tex,w,h):Face, cx:f32,cy:f32,max_w:f32,max_h:f32,alpha:f32) {
    let k=(max_w/w.max(1) as f32).min(max_h/h.max(1) as f32).min(1.0);
    let (w,h)=(w as f32*k,h as f32*k);
    out.push(Draw::Tex{x:cx-w/2.0,y:cy-h/2.0,w,h,tex,alpha});
}

fn cells(n:usize,at:usize,width:f32)->Vec<(usize,f32)> {
    if n==0 {return Vec::new();}
    let count=n.min(3);
    let pitch=(width/(count as f32+0.35)).min(200.0);
    if n<=3 {
        (0..n).map(|i|(i,width/2.0+(i as f32-(n-1) as f32/2.0)*pitch)).collect()
    } else {
        [-1,0,1].into_iter().map(|d|(edit::step_pick(at,d,n),width/2.0+d as f32*pitch)).collect()
    }
}

impl Engine {
    pub(super) fn open_collection_picker(&mut self, uri:String, key:String) {
        self.open_collection_picker_many(uri,vec![key],false);
    }
    pub(super) fn open_collection_picker_many(&mut self,uri:String,keys:Vec<String>,multi:bool) {
        let full=self.organization.collections.len()>=crate::organizer::MAX_COLLECTIONS;
        let choices=edit::choices(self.organization.visible_collections()
            .map(|c|(c.id.as_str(),&c.games)),&keys,!full);
        // At the limit there is no NEW COLLECTION: say why, once.
        if full {set_message(limit_text());}
        if choices.is_empty() {
            if !full {set_message("No available collections".into());}
            return;
        }
        let at=edit::opening_pick(&choices,self.last_collection_target.as_deref());
        if self.collection_picker_faces.is_none() {
            let mut make=|text:&str| {
                let f=quick_value_face(text,true);
                (self.gpu.create_face(&f),f.w,f.h)
            };
            let title=make("ADD TO COLLECTION");
            let new=make("NEW COLLECTION");
            let plus=make("+");
            let empty=make("EMPTY");
            let legend=std::array::from_fn(|i| [("B","Back"),("SWAP","Choose"),("A","Add")].into_iter().map(|(key,label)| {
                let f=super::collection_session::collection_hint_face(key,label,i%2==1,i>=2);
                (self.gpu.create_face(&f),f.w)
            }).collect());
            self.collection_picker_faces=Some(PickerFaces{title,new,plus,empty,legend});
        }
        self.shelves[self.active].release_hold();
        self.cancel_shelves_triggers();
        if multi {self.collection_edit_fan=self.selection_positions(&keys).into_iter().take(5).collect();}
        else {self.collection_edit_fan.clear();}
        self.collection_picker=Some(CollectionPicker{uri,keys,multi,choices,at,opened:Instant::now(),moved:None,accepted:None,returning:None});
    }

    pub(super) fn collection_picker_key(&mut self,code:i32,pressed:bool)->bool {
        if self.collection_picker.is_none() {return false;}
        if !pressed || self.collection_picker.as_ref().is_some_and(|p|p.accepted.is_some()) {return true;}
        let code=crate::controls::menu_action(code,self.controls.menu_swap_ab);
        match code {
            21|22 => {
                let p=self.collection_picker.as_mut().unwrap();
                let d=if code==21 {-1} else {1};
                let next=edit::step_pick(p.at,d,p.choices.len());
                if next!=p.at {p.at=next;p.moved=Some((Instant::now(),d));}
            }
            97|100|108|110 => self.cancel_collection_picker(),
            96 => self.confirm_collection_picker(),
            _ => {}
        }
        true
    }

    fn cancel_collection_picker(&mut self) {
        if let Some(p)=self.collection_picker.take() {
            if p.multi {self.collection_edit=Some(super::collection_session::EditMode::Select{keys:p.keys,action:None});}
        }
        self.last_cart_navigation=Instant::now();
    }

    fn confirm_collection_picker(&mut self) {
        if let Some(p)=self.collection_picker.as_mut() {if p.accepted.is_none(){p.accepted=Some(Instant::now());}}
    }

    fn finish_collection_picker(&mut self) {
        let Some(p)=self.collection_picker.take() else {return;};
        if !p.multi && self.selected_rom_uri().as_deref()!=Some(p.uri.as_str()) {return;}
        match &p.choices[p.at] {
            Choice::Collection(id) => {
                let Some(c)=self.organization.collections.iter().find(|c|&c.id==id) else {return;};
                if p.keys.iter().all(|key|c.games.contains(key)) {return;}
                let name=c.name.clone();
                self.last_collection_target=Some(id.clone());
                self.open_organizer(serde_json::json!({"page":"native_add","keys":p.keys,"id":id,"name":name}));
            }
            Choice::New => self.open_organizer(serde_json::json!({"page":"native_new","keys":p.keys})),
        }
        self.last_cart_navigation=Instant::now();
        // An existing collection: the page stays a moment for the flight
        // home. A new one's name is asked for at once.
        if matches!(p.choices[p.at],Choice::Collection(_)) {
            self.collection_picker=Some(CollectionPicker{returning:Some(Instant::now()),..p});
        }
    }

    /// The cart flying home over the carousel: not drawn in its place.
    pub(super) fn picker_returning_cart(&self)->bool {
        self.collection_picker.as_ref().is_some_and(|p|!p.multi && p.returning.is_some())
    }

    pub(super) fn collection_picker_touch(&mut self,action:u8,x:f32,y:f32)->bool {
        let Some(p)=self.collection_picker.as_mut() else {return false;};
        if !self.settings.touchscreen || action!=2 || p.accepted.is_some() {return true;}
        if y>0.89 { self.cancel_collection_picker();return true; }
        if !(0.42..0.86).contains(&y) {return true;}
        let width=out_w() as f32;
        let hit=cells(p.choices.len(),p.at,width).into_iter()
            .min_by(|a,b|(a.1-x*width).abs().total_cmp(&(b.1-x*width).abs()));
        if let Some((i,_))=hit {
            if i==p.at {self.confirm_collection_picker();}
            else {p.at=i;p.moved=None;}
        }
        true
    }

    pub(super) fn tick_collection_picker(&mut self) {
        if let Some(at)=self.collection_picker.as_ref().and_then(|p|p.returning) {
            if at.elapsed().as_secs_f32()>=ADD_PAUSE_S+HOME_S || self.lid_covered || self.inserted
                || self.game.is_some() {self.collection_picker=None;}
            return;
        }
        if self.collection_picker.as_ref().and_then(|p|p.accepted).is_some_and(|at|at.elapsed()>=Duration::from_millis(360)) {
            self.finish_collection_picker();return;
        }
        if let Some(p)=&self.collection_picker {
            if self.lid_covered || self.inserted || self.game.is_some()
                || self.overlay!=ShelfOverlay::None
                || (!p.multi && self.selected_rom_uri().as_deref()!=Some(p.uri.as_str())) {
                self.collection_picker=None;
            }
        }
    }

    pub(super) fn draw_collection_picker(&self,out:&mut Vec<Draw>) {
        // The others' size beside the one pointed at, and how long the
        // pointed one takes to grow.
        const SMALL:f32=0.87;
        const GROW_S:f32=0.15;
        let (Some(p),Some(f))=(&self.collection_picker,&self.collection_picker_faces) else {return;};
        let (w,h)=(out_w() as f32,OUT_H as f32);
        // Going home: after the pause the page fades out (OUT 110 ms) and
        // its ground with the flight (HOME 360 ms), the carousel under it.
        let home=p.returning.map_or(0.0,|at|ease_in_out((at.elapsed().as_secs_f32()-ADD_PAUSE_S)/HOME_S));
        let fade=p.returning.map_or(1.0,|at|1.0-ease((at.elapsed().as_secs_f32()-ADD_PAUSE_S)/OUT_S));
        let t=ease(p.opened.elapsed().as_secs_f32()/0.36)*fade;
        let ink=menu_style::ink_map();
        out.push(Draw::Ink(None));
        let mut ground=menu_style::menu_ground();
        ground[3]*=1.0-home;
        out.push(Draw::Rect{x:0.0,y:0.0,w,h,colour:ground});
        out.push(Draw::Ink(ink));
        face(out,f.title,w/2.0,h*0.075,w*0.86,23.0,t);
        out.push(Draw::Ink(None));
        let shelf=&self.shelves[self.active];
        // Real source face and V6.5 shadow travel from their carousel pose.
        let accepted=p.accepted.map_or(0.0,|at|ease(at.elapsed().as_secs_f32()/0.36));
        let target_x=cells(p.choices.len(),p.at,w).into_iter().find(|(i,_)|*i==p.at).map(|(_,x)|x).unwrap_or(w/2.0);
        // The cart as far from the title as from the row of collections
        // under it (beta17: it nearly touched the title).
        if p.multi {
            self.draw_selection_fan(w/2.0+(target_x-w/2.0)*accepted,h*(0.29+0.355*accepted),
                w*0.52*(1.0-0.65*accepted),h*0.26*(1.0-0.65*accepted),t*(1.0-accepted),t,out);
        } else if p.returning.is_some() {
            // From its collection back to its place on the shelf, whole.
            let (cx,cy,bw,bh)=(target_x,h*0.645,w*0.34*0.35,h*0.29*0.35);
            let (hx,hy,hw,hh)=shelf.selected_rect().unwrap_or((w/2.0-bw/2.0,cy-bh/2.0,bw,bh));
            let k=(bw/hw.max(1.0)).min(bh/hh.max(1.0));
            let (bw,bh)=(hw*k,hh*k);
            let lerp=|a:f32,b:f32|a+(b-a)*home;
            let (cw,ch)=(lerp(bw,hw),lerp(bh,hh));
            if home>0.0 {
                shelf.draw_selected_at(lerp(cx,hx+hw/2.0)-cw/2.0,lerp(cy,hy+hh/2.0)-ch/2.0,cw,ch,1.0,out);
            }
        } else {
            shelf.draw_selected_centred(w/2.0+(target_x-w/2.0)*accepted,h*(0.29+0.355*accepted),
                w*0.34*(1.0-0.65*accepted),h*0.29*(1.0-0.65*accepted),t,1.0-accepted,out);
        }
        let pitch=(w/(p.choices.len().min(3) as f32+0.35)).min(200.0);
        let motion=if p.choices.len()>3 {
            p.moved.map_or(0.0,|(at,d)|d as f32*pitch*(1.0-ease(at.elapsed().as_secs_f32()/0.22)))
        } else {0.0};
        // The collection pointed at stands a little bigger, as NEW does,
        // growing as the pointer reaches it and the one left shrinking
        // (Siham 2026-12-04: the limit below undid it for a collection
        // with games in it).
        let reached=p.moved.map_or(1.0,|(at,_)|ease(at.elapsed().as_secs_f32()/GROW_S));
        let left=p.moved.map(|(_,d)|(p.at as i32-d).rem_euclid(p.choices.len().max(1) as i32) as usize);
        let grow=|index:usize|{
            let (small,big)=(SMALL,1.0);
            if index==p.at {small+(big-small)*reached}
            else if Some(index)==left {big-(big-small)*reached}
            else {small}
        };
        for (index,cx0) in cells(p.choices.len(),p.at,w) {
            let cx=cx0+motion;
            let selected=index==p.at;
            let base=h*0.73+(1.0-t)*h*0.15;
            let front_h=(h*0.245).min(pitch*0.79);
            let choice=&p.choices[index];
            let collection=match choice {
                Choice::Collection(id)=>self.organization.collections.iter().find(|c|&c.id==id),
                Choice::New=>None,
            };
            let carts=collection.map_or_else(Vec::new,|c|self.showcase_carts(COLLECTION_BASE+c.slot));
            let max_aspect=carts.iter().map(|c|c.1).fold(1.0f32,f32::max);
            let front_h=front_h.min(pitch*0.67/max_aspect)*grow(index);
            if carts.is_empty() {
                // A cart's dashed outline, its sign inside (beta20, choice A).
                let ch=(h*0.19).min(pitch*0.58/0.86)*grow(index);
                let [r,g,b]=menu_style::pill_rgb().map(|x|x as f32/255.0);
                let color=[r,g,b,t*if selected {1.0}else{0.65}];
                super::shelves_grid::dashed_cart(out,cx,base,ch,color);
                out.push(Draw::Ink(ink));
                face(out,if collection.is_some(){f.empty}else{f.plus},cx,base-ch*0.55,ch*0.86-10.0,24.0,t);
                out.push(Draw::Ink(None));
            } else {
                let order:&[(usize,f32)]=match carts.len(){3=>&[(1,-1.0),(2,1.0),(0,0.0)],2=>&[(1,1.0),(0,0.0)],_=>&[(0,0.0)]};
                for &(i,side) in order {
                    let (tex,aspect,shadow,_)=carts[i];
                    let ch=front_h*if side==0.0{1.0}else{0.88};
                    let cw=ch*aspect;
                    let turn=side*0.16;
                    let x=cx+side*front_h*max_aspect*0.27-cw/2.0;
                    let y=base-ch;
                    if let Some(shadow)=shadow {out.push(shadow.draw_turned(x,y,cw,ch,t,turn));}
                    out.push(Draw::Turned{x,y,w:cw,h:ch,tex,alpha:t,turn});
                }
            }
            let label=collection.and_then(|c|self.collection_faces.get(c.slot))
                .and_then(|f|f.as_ref()).map(|(_,_,label)|*label).unwrap_or(f.new);
            let label_y=h*0.815;
            out.push(Draw::Ink(ink));
            face(out,label,cx,label_y,pitch-8.0,20.0,t*if selected{1.0}else{0.72});
            out.push(Draw::Ink(None));
            if selected {
                let c=if ink.is_some(){[0.18,0.18,0.19,t]}else{[0.95,0.95,0.95,t]};
                out.push(Draw::Rect{x:cx-18.0,y:label_y+15.0,w:36.0,h:2.0,colour:c});
            }
        }
        out.push(Draw::Ink(None));
        let first=out.len();
        super::collection_session::draw_collection_hints(&f.legend[usize::from(self.controls.menu_swap_ab)+2*usize::from(ink.is_some())],t,out);
        for draw in &mut out[first..] {if let Draw::Tex{y,..}=draw{*y+=41.0;}}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_rows_and_large_wrapping_picker_are_centred() {
        for n in 1..=3 {
            let row=cells(n,0,480.0);
            assert_eq!(row.len(),n);
            assert!((row.iter().map(|c|c.1).sum::<f32>()/n as f32-240.0).abs()<0.01);
        }
        let row=cells(5,0,480.0);
        assert_eq!(row.iter().map(|c|c.0).collect::<Vec<_>>(),vec![4,0,1]);
        assert_eq!(row[1].1,240.0);
    }
}

/// What the player reads at the last collection there is room for.
pub(super) fn limit_text()->String {
    format!("{} collections already. Remove one to make another.",crate::organizer::MAX_COLLECTIONS)
}
