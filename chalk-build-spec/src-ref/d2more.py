from common import *
from d2 import P,FONTS,WALL,CSS,mark,puck,CX,CY,R0,R1
CSS2=CSS+f'''
.panel{{position:absolute;right:24px;bottom:{TB+16+66+14}px;z-index:30;background:{P["board"]};background-image:{noise(.08,(1,1,1))};border:1px solid {P["line"]};border-radius:16px;color:{P["chalk"]};box-shadow:0 18px 40px rgba(0,0,0,.5);font-family:'Atkinson Hyperlegible',sans-serif}}
.msrch{{height:44px;border-radius:12px;background:{P["slate"]};border:1.5px solid {P["line"]};display:flex;align-items:center;gap:10px;padding:0 14px;font-size:16px}}
.msrch.f{{border-color:{P["yellow"]};box-shadow:0 0 0 3px {P["yellow"]}33}}
.caret{{display:inline-block;width:2px;height:20px;background:{P["yellow"]};margin-left:1px;vertical-align:-4px}}
.grp{{font:700 11px 'Space Mono',monospace;letter-spacing:.08em;text-transform:uppercase;color:{P["muted"]};margin:14px 0 8px;display:flex;justify-content:space-between}}
.chips{{display:flex;flex-wrap:wrap;gap:6px}}
.ch{{height:32px;padding:0 12px;border-radius:10px;border:1.5px solid {P["line"]};background:{P["slate"]};display:inline-flex;align-items:center;font-weight:700;font-size:14px;white-space:nowrap}}
.ch small{{font:400 10.5px 'Space Mono',monospace;color:{P["muted"]};margin-left:7px}}
.ch.mono{{font-family:'Space Mono',monospace;font-size:13.5px}}
.row{{display:flex;align-items:center;gap:12px;padding:10px 12px;border-radius:12px;border:1.5px solid {P["line"]};background:{P["slate"]};margin-bottom:8px}}
.row.on{{background:{P["yellow"]};border-color:{P["yellow"]};color:{P["slate"]}}}
.row .t{{font-weight:700;font-size:15px}} .row .d{{font-size:12.5px;color:{P["muted"]}}} .row.on .d{{color:#3D3A22}}
.row mark{{background:none;color:inherit;text-decoration:underline;text-decoration-color:{P["yellow"]};text-decoration-thickness:3px;text-underline-offset:3px}}
.row.on mark{{text-decoration-color:{P["slate"]}}}
.kbd{{font:700 10.5px 'Space Mono',monospace;border:1px solid {P["line"]};border-radius:5px;padding:2px 6px;color:{P["muted"]}}}
.tog{{width:44px;height:24px;border-radius:99px;background:{P["line"]};position:relative;flex:none}} .tog:after{{content:"";position:absolute;left:3px;top:3px;width:18px;height:18px;border-radius:50%;background:{P["chalk"]}}}
.tog.on{{background:{P["yellow"]}}} .tog.on:after{{left:23px;background:{P["slate"]}}} .tog.lock{{opacity:.6}}
.puck.err{{box-shadow:0 0 0 3px {P["pink"]}66,inset 0 -2px 6px rgba(0,0,0,.4),0 8px 18px rgba(0,0,0,.45)}}
'''
def wheel(slices,hover,label_sz=None):
    pad=60; o=R1+pad; S=2*o; n=len(slices); st=360/n; s=[]
    s.append(f'<svg width="{S}" height="{S}" viewBox="0 0 {S} {S}" style="position:absolute;left:{CX-o}px;top:{CY-o}px;z-index:25;overflow:visible">')
    s.append(f'''<defs><filter id="ds" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#000" flood-opacity=".5"/></filter>
<filter id="chalk"><feTurbulence type="fractalNoise" baseFrequency="1.2" numOctaves="2" seed="3"/><feDisplacementMap in="SourceGraphic" scale="2.2"/></filter>
<filter id="grain" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".9" numOctaves="2" result="t"/><feColorMatrix in="t" values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 .055 0" result="n"/><feComposite in="n" in2="SourceGraphic" operator="in" result="m"/><feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="m"/></feMerge></filter></defs>''')
    g=2.0; s.append('<g filter="url(#ds)">')
    for name,sub,c in slices:
        on=name==hover; r1=R1+12 if on else R1
        s.append(f'<path d="{sector(o,o,R0,r1,c-st/2+g,c+st/2-g)}" fill="{P["yellow"] if on else P["board"]}" stroke="{P["yellow"] if on else P["line"]}" stroke-width="1.5" stroke-linejoin="round" filter="url(#grain)"/>')
    s.append('</g>')
    for name,sub,c in slices:
        on=name==hover
        if not on: s.append(f'<path d="{arc(o,o,R1-10,c-st/2+5,c+st/2-5)}" fill="none" stroke="{P["chalk"]}" stroke-opacity=".28" stroke-width="1.2" stroke-dasharray="7 5" filter="url(#chalk)"/>')
        lx,ly=pt(o,o,(R0+R1)/2+(4 if on else 0),c)
        col=P["slate"] if on else P["chalk"]; sc=P["slate"] if on else P["muted"]
        isz=name[0].isdigit(); fam="Space Mono" if isz else "Atkinson Hyperlegible"
        fs=20 if isz else (19 if len(name)<8 else 16)
        s.append(f'<text x="{lx:.1f}" y="{ly+2:.1f}" text-anchor="middle" font-family="{fam}" font-weight="700" font-size="{fs}" fill="{col}">{name}</text>')
        s.append(f'<text x="{lx:.1f}" y="{ly+19:.1f}" text-anchor="middle" font-family="Space Mono" font-size="10" letter-spacing="1" fill="{sc}">{sub.upper()}</text>')
    s.append(f'<circle cx="{o}" cy="{o}" r="{R0-14}" fill="{P["slate"]}" stroke="#0F1614" filter="url(#ds)"/><circle cx="{o}" cy="{o}" r="{R0-14}" fill="{P["slate"]}" filter="url(#grain)"/>')
    s.append(f'<circle cx="{o}" cy="{o}" r="{R0-26}" fill="none" stroke="{P["chalk"]}" stroke-opacity=".45" stroke-width="1.4" stroke-dasharray="10 4 3 4" filter="url(#chalk)"/>')
    s.append(f'<g transform="translate({o-30},{o-30})">{mark(60)}</g></svg>'); return "".join(s)
def ring(names,start=-90):
    n=len(names); return [(a,b,start+360/n*i) for i,(a,b) in enumerate(names)]
# thumbnails
def th_video(): return '<svg width="104" height="64" viewBox="0 0 104 64"><rect width="104" height="64" fill="#2A2522"/><path d="M0,46 Q26,32 52,42 T104,36 L104,64 L0,64Z" fill="#6B4A3A"/><circle cx="52" cy="28" r="12" fill="rgba(0,0,0,.45)" stroke="#fff" stroke-width="1.4"/><path d="M48,22 L58,28 L48,34Z" fill="#fff"/><rect x="70" y="50" width="30" height="11" rx="2" fill="rgba(0,0,0,.6)"/><text x="85" y="58.5" font-family="Space Mono" font-size="8" fill="#fff" text-anchor="middle">0:42</text></svg>'
def th_doc(col,lab): return f'<svg width="66" height="84" viewBox="0 0 66 84"><rect width="66" height="84" fill="#FBFAF6"/><rect x="8" y="10" width="34" height="5" fill="#2B2B2B"/>'+"".join(f'<rect x="8" y="{22+i*7}" width="{50-(i%3)*8}" height="2.4" fill="#9A9A9A"/>' for i in range(8))+f'<rect x="8" y="70" width="28" height="9" rx="2" fill="{col}"/><text x="22" y="77" font-family="Space Mono" font-size="6.5" font-weight="700" fill="#fff" text-anchor="middle">{lab}</text></svg>'
def th_audio(): return '<svg width="104" height="56" viewBox="0 0 104 56"><rect width="104" height="56" fill="#22302C"/>'+"".join(f'<rect x="{6+i*4.6:.1f}" y="{28-h/2:.1f}" width="2.6" height="{h:.1f}" rx="1.3" fill="#EEE9DA"/>' for i,h in enumerate([6,10,18,26,14,8,20,34,40,28,16,22,30,12,8,18,26,20,10,6,14]))+'</svg>'
def drag_overlay(thumb,fname,cx,cy,caption,th=72):
    b=f'<div class="fr" style="position:absolute;z-index:30;left:{CX-170}px;top:{CY-R1-62}px;width:340px;text-align:center;color:{P["yellow"]};font-size:21px">{caption}</div>'
    b+=f'<svg style="position:absolute;z-index:30;left:{CX-110}px;top:{CY-R1-30}px" width="220" height="10"><path d="M2,6 Q60,1 130,5 T218,4" fill="none" stroke="{P["yellow"]}" stroke-width="2" stroke-linecap="round" opacity=".8"/></svg>'
    b+=f'<div class="thumb" style="left:{cx-124}px;top:{cy+18}px">{thumb}</div><div class="tname" style="left:{cx-128}px;top:{cy+18+th+14}px">{fname}</div><div class="badge" style="left:{cx-34}px;top:{cy+8}px">+</div>'
    b+=CURSOR.replace('class="cur"',f'class="cur" style="left:{cx}px;top:{cy}px"'); return b
AUDIO=[("talk.m4a","MPEG-4 Audio","8.6 MB","m4a")]
def scr(title,body,expstate="idle",drag="photo.png"):
    css,exp=explorer(True,expstate,dragname=drag,extra=AUDIO)
    return page("Slate · "+title,FONTS,CSS2+css,exp+body,WALL,True)
# ---- screens
def more_open():
    conv=["JPG","PDF","WebP","HEIC","AVIF","TIFF","GIF","BMP","ICO"]
    fit=["50 KB","100 KB","200 KB","500 KB","1 MB","2 MB"]
    chips=lambda xs,cls="":"".join(f'<span class="ch {cls}">{x}</span>' for x in xs)
    n=len(conv)+len(fit)+1+3+2
    return scr("more",puck(True)+f'''<div class="panel" style="width:440px;padding:18px 18px 16px">
<div style="display:flex;align-items:center;gap:10px"><span style="font-weight:700;font-size:18px">What should photo.png become?</span><span style="margin-left:auto;opacity:.6">✕</span></div>
<div class="mono" style="font-size:12px;color:{P["muted"]};margin:3px 0 12px">PNG · 2.4 MB · sample file</div>
<div class="msrch f"><svg width="16" height="16" viewBox="0 0 16 16"><circle cx="7" cy="7" r="5.2" fill="none" stroke="{P["muted"]}" stroke-width="1.6"/><path d="M11,11 L15,15" stroke="{P["muted"]}" stroke-width="1.6"/></svg><span style="color:{P["muted"]}"><span class="caret" style="margin:0 2px 0 0"></span>Search {n} actions</span><span class="kbd" style="margin-left:auto">Esc</span></div>
<div class="grp"><span>Convert to</span><span>{len(conv)}</span></div><div class="chips">{chips(conv)}</div>
<div class="grp"><span>Fit under a size</span><span>{len(fit)+1}</span></div><div class="chips">{chips(fit,"mono")}<span class="ch" style="border-style:dashed">Custom size…</span></div>
<div class="grp"><span>Edit</span><span>3</span></div><div class="chips"><span class="ch">Compress</span><span class="ch">Resize to exact size…</span><span class="ch">Remove background</span></div>
<div class="grp"><span>Read the text</span><span>2</span></div><div class="chips"><span class="ch">Text <small>OCR</small></span><span class="ch">Searchable PDF</span></div>
<div style="border-top:1.5px dashed {P["line"]};margin-top:16px;padding-top:12px;display:flex;justify-content:space-between;font-size:12.5px;color:{P["muted"]}"><span>Type to filter · ↑↓ to move</span><span><span class="kbd">Enter</span> makes it</span></div></div>''')
def more_search():
    return scr("more-search",puck(True)+f'''<div class="panel" style="width:440px;padding:18px 18px 16px">
<div style="display:flex;align-items:center;gap:10px"><span style="font-weight:700;font-size:18px">What should photo.png become?</span><span style="margin-left:auto;opacity:.6">✕</span></div>
<div class="mono" style="font-size:12px;color:{P["muted"]};margin:3px 0 12px">PNG · 2.4 MB · sample file</div>
<div class="msrch f"><svg width="16" height="16" viewBox="0 0 16 16"><circle cx="7" cy="7" r="5.2" fill="none" stroke="{P["muted"]}" stroke-width="1.6"/><path d="M11,11 L15,15" stroke="{P["muted"]}" stroke-width="1.6"/></svg><span>pdf<span class="caret"></span></span><span class="mono" style="margin-left:auto;font-size:11.5px;color:{P["muted"]}">2 of 21</span></div>
<div class="grp"><span>Results</span><span></span></div>
<div class="row on"><div><div class="t"><mark>PDF</mark></div><div class="d">One page, the photo at full size → photo.pdf</div></div><span class="kbd" style="margin-left:auto;color:{P["slate"]};border-color:{P["slate"]}66">Enter</span></div>
<div class="row"><div><div class="t">Searchable <mark>PDF</mark></div><div class="d">Reads the text in the photo (OCR) → photo-searchable.pdf</div></div></div>
<div class="fr" style="font-size:15px;color:{P["muted"]};margin:12px 2px 2px">Not it? Try “ico”, “webp” or “kb”.</div>
<div style="border-top:1.5px dashed {P["line"]};margin-top:12px;padding-top:12px;display:flex;justify-content:space-between;font-size:12.5px;color:{P["muted"]}"><span>↑↓ to move · Esc to close</span><span><span class="kbd">Enter</span> makes it</span></div></div>''')
VID=ring([("MP4","Convert"),("GIF","Convert"),("MP3","Audio only"),("Compress","Edit"),("More","All actions"),("25 MB","Fit under"),("10 MB","Fit under"),("20 MB","Fit under")])
def cur_for(slices,hover,dr=-8,da=-14):
    c=[x[2] for x in slices if x[0]==hover][0]; x,y=pt(CX,CY,R1+dr,c+da); return int(x),int(y)
def vid():
    cx,cy=cur_for(VID,"10 MB")
    return scr("video",puck(True)+wheel(VID,"10 MB")+drag_overlay(th_video(),"intro.mp4",cx,cy,"makes intro-10mb.mp4",64),"drag","intro.mp4")
PDF=ring([("JPG","Each page"),("PNG","Each page"),("Text","Extract"),("Password","Protect"),("More","All actions"),("Merge","Join files"),("Compress","Smaller"),("Split","Into pages")])
def pdf():
    cx,cy=cur_for(PDF,"Compress")
    return scr("pdf",puck(True)+wheel(PDF,"Compress")+drag_overlay(th_doc("#C8342B","PDF"),"resume.pdf",cx,cy,"makes resume-compressed.pdf",84),"drag","resume.pdf")
DOC=ring([("PDF","Convert"),("Text","Convert"),("HTML","Web page"),("PNG","Image"),("ZIP","Archive"),("More","All actions")],start=-90-120)
def doc():
    cx,cy=cur_for(DOC,"PDF",dr=-4,da=8)
    return scr("word",puck(True)+wheel(DOC,"PDF")+drag_overlay(th_doc("#2B5FB4","DOCX"),"notes.docx",cx,cy,"makes notes.pdf",84),"drag","notes.docx")
AUD=ring([("M4A","Convert"),("WAV","Convert"),("FLAC","Convert"),("Trim","Edit"),("More","All actions"),("Join","With others"),("MP3","Convert"),("Even out","Volume")])
def aud():
    cx,cy=cur_for(AUD,"MP3")
    return scr("audio",puck(True)+wheel(AUD,"MP3")+drag_overlay(th_audio(),"talk.m4a",cx,cy,"makes talk.mp3",56),"drag","talk.m4a")
def err():
    b=puck().replace('class="puck"','class="puck err"')+f'''<div class="card slatecard" style="width:350px;padding:18px 18px 16px;border-color:{P["pink"]}88">
<div style="display:flex;justify-content:space-between;align-items:center"><span class="lab" style="color:{P["pink"]}">● Didn't finish</span><span class="mono" style="font-size:13px;color:{P["muted"]}">0:03</span></div>
<div class="ui" style="font-weight:700;font-size:19px;margin:8px 0 4px">Couldn't read intro.mp4</div>
<div class="ui" style="font-size:14px;color:{P["chalk"]};line-height:1.45">The video stops partway through, so it may be damaged or still downloading. Nothing was made.</div>
<div class="mono" style="font-size:12px;color:{P["muted"]};margin:10px 0 14px">intro.mp4 is unchanged · Fit under 10 MB</div>
<div style="display:flex;gap:6px"><span class="ui" style="height:34px;padding:0 15px;border-radius:99px;background:{P["pink"]};color:{P["slate"]};display:inline-flex;align-items:center;font-weight:700;font-size:13.5px">Try again</span><span class="ui" style="height:34px;padding:0 15px;border-radius:99px;border:1.5px solid {P["chalk"]}66;display:inline-flex;align-items:center;font-weight:700;font-size:13.5px">Show file</span><span class="ui" style="height:34px;padding:0 15px;border-radius:99px;display:inline-flex;align-items:center;font-weight:700;font-size:13.5px;color:{P["muted"]}">Dismiss</span></div></div>'''
    return scr("error",b)
def settings():
    def corner_opt(pos,on):
        # mini screen 116x72 with taskbar, puck dot
        tb=f'<rect x="0" y="62" width="116" height="10" fill="#101614"/><rect x="113" y="64" width="1" height="6" fill="{P["muted"]}"/>'
        px={"tl":(10,10),"tr":(98,10),"bl":(10,48),"br":(98,48)}[pos]
        col=P["yellow"] if on else P["chalk"]
        gap=f'<path d="M{px[0]+4},{px[1]+10} L{px[0]+4},60" stroke="{P["yellow"]}" stroke-width="1" stroke-dasharray="2 2"/>' if on else ""
        svg=f'<svg width="100" height="62" viewBox="0 0 116 72"><rect width="116" height="72" rx="5" fill="{P["slate"]}"/>{tb}<circle cx="{px[0]+4}" cy="{px[1]+4}" r="6" fill="{col}"/>{gap}</svg>'
        lab={"tl":"Top left","tr":"Top right","bl":"Bottom left","br":"Bottom right"}[pos]
        return f'<div style="padding:8px;border-radius:12px;border:1.5px solid {P["yellow"] if on else P["line"]};{"box-shadow:0 0 0 3px "+P["yellow"]+"33;" if on else ""}text-align:center">{svg}<div style="font-weight:700;font-size:13px;margin-top:6px;color:{P["yellow"] if on else P["chalk"]}">{lab}</div></div>'
    rowx=lambda t,d,tog:f'<div style="display:flex;align-items:center;gap:14px;padding:12px 0;border-top:1.5px dashed {P["line"]}"><div style="flex:1"><div style="font-weight:700;font-size:15px">{t}</div><div style="font-size:13px;color:{P["muted"]};margin-top:2px">{d}</div></div>{tog}</div>'
    b=puck()+f'''<div class="panel" style="width:560px;padding:20px 22px 18px;bottom:{TB+16+66+14}px">
<div style="display:flex;align-items:center;gap:12px">{mark(26)}<span class="fr" style="font-size:24px">Settings</span><span style="margin-left:auto;opacity:.6">✕</span></div>
<div class="grp" style="margin-top:16px"><span>Which corner</span><span></span></div>
<div style="display:grid;grid-template-columns:repeat(4,1fr);gap:8px">{corner_opt("tl",0)}{corner_opt("tr",0)}{corner_opt("bl",0)}{corner_opt("br",1)}</div>
<div style="font-size:13px;color:{P["muted"]};margin:10px 0 6px;line-height:1.4">Bottom corners sit <b style="color:{P["chalk"]}">just above the taskbar</b>, clear of the Show desktop strip at the far right.</div>
{rowx("Start with Windows","Rests in the corner when you sign in.",'<span class="tog on"></span>')}
{rowx("Open the wheel when a file reaches the corner","This is how it works, so it stays on.",'<span class="tog on lock"></span>')}
{rowx("Save new files next to the original","Originals are never changed or moved.",'<span class="tog on lock"></span>')}
<div style="border-top:1.5px dashed {P["line"]};padding-top:12px;font-size:13px;color:{P["muted"]}">Everything runs on this PC. No account, and no files are uploaded.</div></div>'''
    return scr("settings",b)
PAGES={"more":more_open,"more-search":more_search,"video-wheel":vid,"pdf-wheel":pdf,"word-wheel":doc,"audio-wheel":aud,"error":err,"settings":settings}
WC=(CX-R1-150,CY-R1-80,2*R1+220,850-(CY-R1-80))
CROPS={"more":(960,200,480,650),"more-search":(960,200,480,650),"video-wheel":WC,"pdf-wheel":WC,"word-wheel":WC,"audio-wheel":WC,"error":(1040,500,400,350),"settings":(840,200,600,650)}
