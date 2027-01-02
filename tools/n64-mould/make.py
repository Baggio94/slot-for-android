"""The opened N64 cart: back shell (SVG), board (PNG, with and without its battery) and core chip (SVG).
Same plan as the Mega Drive's board: title chip on top, cores in the middle, contacts at the foot.

Usage: python3 tools/n64-mould/make.py   (writes assets/home/n64_{shell,chip}.svg and n64_board*.png)
Needs Pillow and the Inter font. The cart's outline is read from the shell already there; FEET and the
title chip are the numbers of home_art.rs."""
import pathlib, random, re
from PIL import Image, ImageDraw, ImageFont, ImageFilter
out = pathlib.Path(__file__).resolve().parents[2] / 'assets/home'
W, H, K, SS = 312, 200, 3, 3
S = K * SS
GREEN=(58,154,60,255); EDGE=(43,122,46,255); TRACE=(88,180,83,255); VIA=(116,196,102,255); VIA_IN=(29,74,29,255)
CHIP=(26,26,26,255); DOT=(51,51,51,255); PIN=(179,179,184,255); GOLD=(212,169,60,255); GOLD_D=(186,146,48,255)
SILK=(238,245,230,255); SMD=(222,173,140,255); SMD_END=(200,200,204,255)
METAL=(191,192,198,255); METAL_EDGE=(140,141,147,255); METAL_IN=(218,219,223,255)
BOLD='/usr/share/fonts/opentype/inter/Inter-Bold.otf'
FEET=[(30,86,80,46),(116,86,80,46),(202,86,80,46)]
PADS=12
def pad_x(w): 
    step=(w-7)/PADS
    return [3.5+i*step+(step-3)/2 for i in range(PADS)]
OUTLINE=[(26,46),(32,38),(280,38),(286,46),(286,92),(283.5,94.5),(283.5,101.5),(286,104),(286,163),(280,167),(270,167),(270,188.5),(42,188.5),(42,167),(32,167),(26,163),(26,104),(28.5,101.5),(28.5,94.5),(26,92)]

def s(v): return round(v*S)
def board(battery):
    img=Image.new('RGBA',(W*S,H*S),(0,0,0,0)); d=ImageDraw.Draw(img)
    def R(x,y,w,h,f,r=0,o=None,lw=0): d.rounded_rectangle([s(x),s(y),s(x+w),s(y+h)],radius=s(r),fill=f,outline=o,width=s(lw) if lw else 0)
    def C(x,y,r,f=None,o=None,lw=0): d.ellipse([s(x-r),s(y-r),s(x+r),s(y+r)],fill=f,outline=o,width=s(lw) if lw else 0)
    def L(p,w=.7):
        d.line([(s(a),s(b)) for a,b in p],fill=TRACE,width=s(w),joint='curve')
        for a,b in p: C(a,b,w/2,TRACE)
    def V(x,y,r=1.35): C(x,y,r,VIA); C(x,y,r*.5,VIA_IN)
    def T(x,y,t,z,a='la',f=SILK): d.text((s(x),s(y)),t,font=ImageFont.truetype(BOLD,s(z)),fill=f,anchor=a)
    def chip(x,y,w,h,n):
        step=(w-4)/n; pw=min(3,step*.52)
        for i in range(n):
            px=x+2+i*step+(step-pw)/2; R(px,y-2.8,pw,4,PIN); R(px,y+h-1.2,pw,4,PIN)
        R(x,y,w,h,CHIP,.8); d.pieslice([s(x-2.2),s(y+h/2-2.2),s(x+2.2),s(y+h/2+2.2)],-90,90,fill=DOT)
    def smd(x,y):
        R(x,y,6,3.2,SMD); R(x,y,1.5,3.2,SMD_END); R(x+4.5,y,1.5,3.2,SMD_END)
    d.polygon([(s(a),s(b)) for a,b in OUTLINE],fill=GREEN)
    # copper first, everything else sits on it
    x0,x1,n=46,266,25; step=(x1-x0)/n
    for i in range(n):
        c=x0+(i+.5)*step; hx=156+(c-156)*.93
        top=141 if i%2 else 146
        L([(c,170),(c,160),(hx,154),(hx,top)],.65); V(hx,top)
    for x,y,w,h in FEET:
        for j,px in enumerate(pad_x(w)):
            if j%2: L([(x+px+1.5,y+h),(x+px+1.5,y+h+3.2)],.6)
    for i in range(9): L([(174+i*11,75),(174+i*11,79+(i%3)*1.6)],.6)
    L([(33,72),(33,81.5),(150,81.5)]); L([(100,79),(162,79),(162,64)]); L([(279,79),(279,83.4),(200,83.4)])
    rnd=random.Random(4)
    for x,y in [(38,63),(44,66),(36,69),(52,72),(60,64),(66,70),(74,66),(80,74),(156,42),(160,76),(33,140),(39,148),(35,156),(279,140),(273,149),(277,157),(48,139),(264,139),(90,42),(284,60)]: V(x,y,1.2)
    for x,y,w,h in FEET:
        R(x,y,w,h,None,1.6,SILK,.6)
        for px in pad_x(w): R(x+px,y+3,3,4.2,GOLD); R(x+px,y+h-7.2,3,4.2,GOLD)
    # contacts, clear of the foot
    for i in range(n):
        x=x0+i*step+step*.15; R(x,168,step*.7,20.5,GOLD); R(x,168,step*.7,1.1,GOLD_D)
    T(45,163.5,'1',5,'rm'); T(268,163.5,'25',5,'lm')
    T(33,44,'NUS-SLOT',6.6); T(33,52.5,'REV 1',6.2)
    chip(168,48,112,24,16)
    chip(130,46,26,10,4); T(143,64,'CIC',4.6,'mm')
    smd(131,70); smd(145,70)
    cx,cy=100,58
    if battery:
        # the coin and its clip, as on the Super Nintendo's
        lay=Image.new('RGBA',img.size,(0,0,0,0)); q=ImageDraw.Draw(lay)
        q.ellipse([s(cx-14),s(cy-14),s(cx+14),s(cy+14)],fill=METAL,outline=METAL_EDGE,width=s(.7))
        q.rounded_rectangle([s(cx-2.6),s(cy-10),s(cx+2.6),s(cy+16.5)],radius=s(1),fill=METAL_IN,outline=METAL_EDGE,width=s(.55))
        q.rounded_rectangle([s(cx-3.6),s(cy-18),s(cx+3.6),s(cy-11.5)],radius=s(.8),fill=METAL_IN,outline=METAL_EDGE,width=s(.55))
        img.alpha_composite(lay.rotate(40,center=(s(cx),s(cy)),resample=Image.BICUBIC))
        d=ImageDraw.Draw(img)
    else:
        for bx in (cx-17,cx+11): R(bx,cy-6,6,12,METAL,.8,METAL_EDGE,.5); R(bx+2,cy-3,2,6,VIA_IN)
        T(cx,cy,'BAT',6,'mm')
    # the board's own shadow on the shell's floor
    a=img.getchannel('A'); sh=Image.new('RGBA',img.size,(0,0,0,0))
    sh.putalpha(a.filter(ImageFilter.GaussianBlur(s(1.7))).point(lambda v:int(v*.55)))
    base=Image.new('RGBA',img.size,(0,0,0,0)); base.alpha_composite(sh,(0,s(1.6))); base.alpha_composite(img)
    return base.resize((W*K,H*K),Image.LANCZOS)

for b,n in ((False,''),(True,'_battery')): board(b).save(f'{out}/n64_board{n}.png')

path=re.search(r'<clipPath id="outline"><path d="([^"]+)"',(out / 'n64_shell.svg').read_text())[1]
# The rim is the outline, the floor the same shape 8 px in; the wall throws its shade on it.
floor='M8 193V42Q8 38 12 36.2Q74 8.4 156 8.4Q238 8.4 300 36.2Q304 38 304 42V193Z'
ribs=''.join(f'<rect x="{x-1.6}" y="8" width="3.2" height="34" rx="1.2" fill="#ff00ff" stroke="#400040" stroke-width=".8"/>' for x in (67,245))
posts=''.join(f'<circle cx="{x}" cy="180" r="6.4" fill="#ff00ff" stroke="#400040" stroke-width=".7"/><circle cx="{x}" cy="180" r="2.6" fill="#400040"/>' for x in (24,288))
pegs=''.join(f'<circle cx="{x}" cy="98" r="3.4" fill="#ff00ff" stroke="#400040" stroke-width=".6"/>' for x in (22.6,289.4))
open(f'{out}/n64_shell.svg','w').write(f'''<svg xmlns="http://www.w3.org/2000/svg" width="312" height="200" viewBox="0 0 312 200"><defs><clipPath id="outline"><path d="{path}"/></clipPath><clipPath id="floor"><path d="{floor}"/></clipPath></defs><g clip-path="url(#outline)"><path d="{path}" fill="#ff00ff"/><path d="{floor}" fill="#800080"/><g clip-path="url(#floor)">{ribs}<g fill="none" stroke="#000">'''+''.join(f'<path d="{floor}" transform="translate(0 {i*.16:.2f})" stroke-width="{1.5+i*1.1:.1f}" stroke-opacity=".033"/>' for i in range(16))+f'''</g>{pegs}{posts}</g></g></svg>''')
w,h=80,46
pins=''.join(f'<rect x="{x:.2f}" y="{y}" width="3" height="6.6" fill="#b3b3b8"/>' for x in pad_x(w) for y in (0,h-6.6))
open(f'{out}/n64_chip.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{pins}<rect x="1.5" y="5" width="{w-3}" height="{h-10}" rx="1.6" fill="#1a1a1a"/><path d="M1.5 {h/2-3.4}a3.4 3.4 0 0 1 0 6.8z" fill="#333333"/></svg>')
