#!/usr/bin/env python3
"""Testbilder und Zusammensetzen für docs/images/library.png.

    picture.py library <neuer ordner>   legt eine Library mit erfundenen Bildern an
    picture.py compose <fenster.png>    setzt das Fenster auf den Hintergrund

Ablauf: „README picture“ in DEVELOPMENT.md. Braucht Pillow.
"""
import json
import math
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
TARGET = HERE.parent.parent / "docs/images/library.png"
MARGIN = (160, 150)
SHADOW_OFFSET, SHADOW_BLUR, SHADOW_ALPHA = 36, 40, 0.5


def ft(s,w=400):
    f=ImageFont.truetype('/System/Library/Fonts/SFNS.ttf',s)
    try: f.set_variation_by_axes([{'Width':100,'Optical Size':min(28,max(17,s/2)),'GRAD':400,'Weight':w}.get(a['name'].decode() if isinstance(a['name'],bytes) else a['name'],a['default']) for a in f.get_variation_axes()])
    except Exception as e: print(e)
    return f
def new(w,h,c): i=Image.new('RGB',(w,h),c); return i,ImageDraw.Draw(i)
def rr(d,x,y,w,h,r,c,o=None,l=2): d.rounded_rectangle((x,y,x+w,y+h),r,fill=c,outline=o,width=l)
def tx(d,x,y,t,s,c,w=400,a='la'): d.text((x,y),t,font=ft(s,w),fill=c,anchor=a)
def website():
    i,d=new(1440,960,'#fbf7f0'); tx(d,80,56,'Juniper Coffee',34,'#2c3a2e',700)
    for k,t in enumerate(('Menu','Beans','Visit')): tx(d,1060+k*120,62,t,26,'#5d6b5f')
    tx(d,80,250,'Slow mornings,',92,'#2c3a2e',700); tx(d,80,360,'good coffee.',92,'#2c3a2e',700)
    tx(d,80,500,'Roasted on site, served until four.',32,'#6b776c'); rr(d,80,590,270,80,40,'#c8643c'); tx(d,215,630,'See the menu',28,'#ffffff',600,'mm')
    d.ellipse((860,240,1340,720),fill='#e8d9bf'); d.ellipse((930,310,1270,650),fill='#ffffff'); d.ellipse((965,345,1235,615),fill='#6f4528'); d.ellipse((1030,410,1170,550),fill='#c99b6b')
    d.arc((1230,400,1350,560),-90,90,fill='#ffffff',width=26); rr(d,0,860,1440,100,0,'#2c3a2e'); tx(d,80,910,'Open today, 7:30 to 16:00',28,'#fbf7f0',500,'lm'); return i
def chart():
    i,d=new(1400,900,'#ffffff'); tx(d,70,60,'Visitors per week',44,'#1f2937',700); tx(d,70,124,'January to March',28,'#6b7280')
    for k in range(5): y=240+k*130; d.line((70,y,1330,y),fill='#e5e7eb',width=2)
    for k,v in enumerate((210,260,235,300,340,320,390,430,410,480,455,510)): rr(d,90+k*104,760-v,64,v,10,'#3b82f6' if k<11 else '#f97316')
    for k in range(12): tx(d,122+k*104,800,str(k+1),24,'#6b7280',400,'mm')
    return i
def boxes(d,b,c):
    for x,y,w,h,t,s in b:
        rr(d,x,y,w,h,18,c[0],c[1],3); tx(d,x+28,y+28,t,30,c[2],600); tx(d,x+28,y+74,s,24,c[3])
def arrow(d,x1,y1,x2,y2,c,l=4):
    d.line((x1,y1,x2,y2),fill=c,width=l); a=math.atan2(y2-y1,x2-x1)
    d.polygon([(x2,y2)]+[(x2-18*math.cos(a+s),y2-18*math.sin(a+s)) for s in(.45,-.45)],fill=c)
def plan():
    i,d=new(1500,860,'#20242c'); tx(d,60,50,'Launch plan',44,'#f3f4f6',700); c=('#2b313c','#4b5566','#f3f4f6','#9ca3af')
    boxes(d,[(60,160,400,150,'Write the invite','Draft by Friday'),(560,160,380,150,'Book the venue','Room for forty'),(1040,160,400,150,'Send invitations','Two weeks ahead'),(310,480,400,150,'Order stickers','Ask for a sample'),(820,480,400,150,'Rehearse','Once, out loud')],c)
    for a in((460,235,552,235),(940,235,1032,235),(260,310,440,472),(1240,310,1060,472),(710,555,812,555)): arrow(d,*a,'#7c8aa0')
    return i
def steps():
    i,d=new(1600,420,'#f5f3ff')
    for k,(t,c) in enumerate((('Plan','#8b5cf6'),('Build','#f59e0b'),('Try it','#0ea5e9'),('Ship','#22c55e'))):
        x=70+k*390; rr(d,x,130,290,160,80 if k==2 else 22,c); tx(d,x+145,210,t,44,'#ffffff',700,'mm')
        if k<3: arrow(d,x+300,210,x+380,210,'#6b7280',6)
    return i
def recipe():
    i,d=new(900,1240,'#fffdf8'); rr(d,0,0,900,430,0,'#e9b872'); d.ellipse((220,60,680,520),fill='#fffdf8'); d.ellipse((265,105,635,475),fill='#d9542b')
    for x,y in((340,200),(470,170),(540,300),(390,340),(460,260)): d.ellipse((x,y,x+56,y+56),fill='#f6e7c1')
    tx(d,70,580,'Tomato tart',66,'#3b2a1a',700); tx(d,70,676,'35 minutes, serves four',30,'#8a7560')
    for k,t in enumerate(('1 sheet of puff pastry','4 ripe tomatoes','100 g soft cheese','Basil, salt and pepper')): d.ellipse((74,778+k*88,98,802+k*88),outline='#d9542b',width=4); tx(d,126,770+k*88,t,34,'#3b2a1a')
    return i
def mapp():
    i,d=new(1400,940,'#e7efe2'); d.polygon([(0,560),(300,500),(620,640),(1000,560),(1400,690),(1400,940),(0,940)],fill='#a9d3ea')
    for a in((0,160,1400,300),(0,420,1400,380),(360,0,300,520),(820,0,900,580),(1160,0,1120,620)): d.line(a,fill='#ffffff',width=26)
    for x,y,w,h in((60,30,220,100),(430,40,320,130),(960,60,140,150),(440,260,330,90),(960,300,120,60),(60,250,200,110)): rr(d,x,y,w,h,14,'#cfdcc7')
    d.ellipse((575,290,665,380),fill='#dc4a3a'); d.polygon([(582,352),(658,352),(620,430)],fill='#dc4a3a'); d.ellipse((602,317,638,353),fill='#ffffff'); tx(d,690,316,'Meeting point',36,'#26332a',700); tx(d,420,700,'Harbour',40,'#3b7fa3',600); return i
def notes():
    i,d=new(1100,800,'#fff8d6'); tx(d,70,60,'Packing list',50,'#4a3f12',700)
    for k,(t,o) in enumerate((('Charger and cable',1),('Sketchbook',1),('Rain jacket',0),('Train tickets',0),('Snacks',1))):
        y=180+k*110; rr(d,74,y,46,46,10,'#e0b400' if o else '#fff8d6','#e0b400',4)
        if o: d.line((84,y+24,94,y+34,111,y+13),fill='#ffffff',width=6)
        tx(d,150,y,t,38,'#4a3f12')
    return i
def colours():
    i,d=new(1400,700,'#111317')
    for k,(c,t) in enumerate((('#ef476f','Coral'),('#ffd166','Honey'),('#06d6a0','Mint'),('#118ab2','Lake'),('#8338ec','Iris'))): rr(d,60+k*262,80,232,420,28,c); tx(d,60+k*262,530,t,34,'#f3f4f6',600); tx(d,60+k*262,580,c,28,'#9ca3af')
    return i
def budget():
    i,d=new(1300,900,'#ffffff'); tx(d,70,56,'Trip budget',48,'#1f2937',700)
    for k,(a,b) in enumerate((('Train','118.00'),('Hotel, two nights','236.00'),('Food','90.00'),('Museum','24.00'),('Total','468.00'))):
        y=170+k*130; rr(d,60,y,1180,110,14,'#ecfdf5' if k==4 else '#f3f4f6'); w=700 if k==4 else 400
        tx(d,100,y+55,a,36,'#1f2937',w,'lm'); tx(d,1200,y+55,b,36,'#1f2937',w,'rm')
    return i
def weather():
    i,d=new(1400,800,'#1d4e89'); tx(d,80,60,'Harbour',44,'#ffffff',600); tx(d,80,130,'18°',190,'#ffffff',700); d.ellipse((1020,90,1260,330),fill='#ffd166')
    for k,(t,g) in enumerate((('Mon','17°'),('Tue','19°'),('Wed','16°'),('Thu','20°'),('Fri','21°'))): x=80+k*252; rr(d,x,470,232,250,24,'#2c65a8'); tx(d,x+116,540,t,34,'#cfe3f7',400,'mm'); tx(d,x+116,630,g,56,'#ffffff',700,'mm')
    return i
def chat():
    i,d=new(1100,900,'#eef2f6')
    for k,(t,me) in enumerate((('Are we still on for Friday?',0),('Yes, seven at the harbour.',1),('I will bring the map.',0),('And I bring snacks.',1))):
        w=620; x=420 if me else 60; y=70+k*200; rr(d,x,y,w,130,44,'#0f9d8a' if me else '#ffffff'); tx(d,x+44,y+65,t,36,'#ffffff' if me else '#1f2937',400,'lm')
    return i
def week():
    i,d=new(1500,900,'#ffffff'); tx(d,60,46,'This week',46,'#1f2937',700)
    for k,t in enumerate(('Mon','Tue','Wed','Thu','Fri')): x=60+k*280; tx(d,x,140,t,30,'#6b7280'); d.line((x-14,140,x-14,860),fill='#e5e7eb',width=2)
    for c,y,h,t,f in ((0,210,150,'Planning','#dbeafe'),(1,330,210,'Workshop','#fde68a'),(2,210,120,'Dentist','#fecaca'),(2,480,200,'Writing','#dcfce7'),(3,390,150,'Review','#ede9fe'),(4,250,300,'Launch','#ffd6a5')): rr(d,60+c*280,y,250,h,16,f); tx(d,82+c*280,y+20,t,30,'#1f2937',600)
    return i
def signup():
    i,d=new(1000,1100,'#f7f5ff'); rr(d,90,90,820,920,36,'#ffffff','#e2dcfb',3); tx(d,160,160,'Create account',56,'#2e1f5e',700)
    for k,t in enumerate(('Name','Email','Password')): y=290+k*170; tx(d,160,y,t,30,'#6b6490'); rr(d,160,y+46,680,84,16,'#f7f5ff','#cfc6f5',3)
    rr(d,160,850,680,96,48,'#6d4aff'); tx(d,500,898,'Sign up',36,'#ffffff',600,'mm'); return i
def track():
    i,d=new(1500,800,'#15181e'); tx(d,70,56,'Morning run',46,'#ffffff',700); tx(d,70,122,'6.4 km in 36 minutes',30,'#9ca3af')
    p=[(70+x*8.5,520-130*math.sin(x/17)-60*math.sin(x/6.3)) for x in range(161)]; d.polygon(p+[(1430,720),(70,720)],fill='#12413c'); d.line(p,fill='#2dd4bf',width=8,joint='curve')
    return i


def rect(x, y, w, h):
    return {"shape": {"type": "rect", "rect": {"x": x, "y": y, "w": w, "h": h}, "line": 3.0}, "color": "red"}


def red_arrow(x1, y1, x2, y2):
    ends = {"from": {"x": x1, "y": y1}, "to": {"x": x2, "y": y2}}
    return {"shape": {"type": "arrow", **ends, "line": 5.0}, "color": "red"}


def red_text(x, y, text, size):
    return {"shape": {"type": "text", "at": {"x": x, "y": y}, "text": text, "size": size}, "color": "red"}


def library(out):
    # Name, Bild, Zuschnitt, Anmerkungen; das Neueste zuerst wie in der App.
    entries = [
        ("Trip budget", budget(), None, []),
        ("Weather", weather(), None, []),
        ("Chat", chat(), None, []),
        ("Website", website(), None, []),
        ("Visitors", chart(), None, [red_arrow(1050, 130, 1216, 232), red_text(700, 70, "Best week!", 28.0)]),
        ("Recipe", recipe(), None, []),
        ("Next steps", steps(), None, []),
        ("Launch plan", plan(), None, [rect(544, 144, 412, 182)]),
        ("Map", mapp(), {"x": 200, "y": 150, "w": 1000, "h": 660}, []),
        ("Packing", notes(), None, []),
        ("Colours", colours(), None, []),
        ("Homepage idea", website(), {"x": 700, "y": 180, "w": 740, "h": 600}, []),
        ("This week", week(), None, []),
        ("Sign-up form", signup(), None, []),
        ("Morning run", track(), None, []),
    ]
    # Nie in einen vorhandenen Ordner schreiben, es könnte eine echte Library sein.
    out.mkdir(parents=True)
    for k, (name, image, crop, objects) in enumerate(entries):
        minute = 59 - k * 3
        folder = out / f"20270101-10{minute:02d}00-000-{k:04x}"
        folder.mkdir()
        image.save(folder / "original.png")
        meta = {
            "version": 1, "name": name, "captured_at": f"2027-01-01T10:{minute:02d}:00+01:00",
            "mode": "region", "app_name": None, "window_title": None,
            "width": image.width, "height": image.height, "scale": 2.0,
        }
        (folder / "meta.json").write_text(json.dumps(meta))
        if crop or objects:
            # Der leere Stempel lässt die App edited.png beim Start erzeugen.
            s = os.stat(folder / "original.png")
            stamps = {
                "original": {"len": s.st_size, "modified_ns": s.st_mtime_ns},
                "result": {"len": 0, "modified_ns": 0},
            }
            edits = {"version": 1, "crop": crop, "objects": objects, "stamps": stamps}
            (folder / "edits.json").write_text(json.dumps(edits))
    (out / ".settings.json").write_text(json.dumps({"thumb_size": 290.0}))


def compose(window_file):
    window = Image.open(window_file).convert("RGBA")
    with tempfile.TemporaryDirectory() as tmp:
        png = Path(tmp) / "background.png"
        subprocess.run(
            ["sips", "-s", "format", "png", str(HERE / "background.svg"), "--out", str(png)],
            check=True, stdout=subprocess.DEVNULL,
        )
        picture = Image.open(png).convert("RGBA")
    expected = (picture.width - 2 * MARGIN[0], picture.height - 2 * MARGIN[1])
    if abs(window.width - expected[0]) > 4 or abs(window.height - expected[1]) > 80:
        sys.exit(f"Das Fenster ist {window.size} groß, erwartet etwa {expected} (960 × 680 Punkte, Retina).")
    shadow = Image.new("RGBA", picture.size, (0, 0, 0, 0))
    alpha = window.getchannel("A").point(lambda v: int(v * SHADOW_ALPHA))
    shadow.paste((0, 0, 0, 255), (MARGIN[0], MARGIN[1] + SHADOW_OFFSET), alpha)
    picture = Image.alpha_composite(picture, shadow.filter(ImageFilter.GaussianBlur(SHADOW_BLUR)))
    picture.alpha_composite(window, MARGIN)
    picture.convert("RGB").save(TARGET, optimize=True)
    print(TARGET, picture.size)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["library", out]:
            library(Path(out))
        case ["compose", window]:
            compose(window)
        case _:
            sys.exit(__doc__)
