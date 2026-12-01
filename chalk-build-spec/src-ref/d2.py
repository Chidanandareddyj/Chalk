from common import *
P=dict(slate="#1A2421",board="#22302C",line="#3A4A45",chalk="#EEE9DA",muted="#AAB5AC",yellow="#F4D35E",pink="#F4A3A3",paper="#F7F1E1",pen="#24324A")
FONTS="family=Fraunces:ital,opsz,wght@0,9..144,400;1,9..144,400;1,9..144,500&family=Atkinson+Hyperlegible:wght@400;700&family=Space+Mono:wght@400;700"
WALL=wallpaper("#5E5A57","#A08C7D","#5A4F49","#463D38","#332C29")
def mark(s=30,dash=P["chalk"],hi=P["yellow"]):
    out=[f'<svg width="{s}" height="{s}" viewBox="0 0 32 32">']
    for k in range(8):
        c=-90+45*k; col=hi if c==180 else dash
        out.append(f'<path d="{arc(16,16,11.5,c-15,c+15)}" fill="none" stroke="{col}" stroke-width="{3.6 if c==180 else 2.6}" stroke-linecap="round"/>')
    out.append(f'<circle cx="16" cy="16" r="2.4" fill="{dash}"/></svg>'); return "".join(out)
CX,CY=1180,598; R0,R1=98,214
CSS=f'''
.mono{{font-family:'Space Mono',monospace}} .ui{{font-family:'Atkinson Hyperlegible',sans-serif}} .fr{{font-family:Fraunces,serif;font-style:italic}}
.puck{{position:absolute;right:24px;bottom:{TB+16}px;width:66px;height:66px;border-radius:50%;background:{P["slate"]};background-image:{noise(.09,(1,1,1))};box-shadow:inset 0 1px 0 rgba(255,255,255,.08),inset 0 -2px 6px rgba(0,0,0,.4),0 8px 18px rgba(0,0,0,.45);display:grid;place-items:center;z-index:20;border:1px solid #0F1614}}
.puck.live{{box-shadow:0 0 0 3px {P["yellow"]}55,inset 0 -2px 6px rgba(0,0,0,.4),0 8px 18px rgba(0,0,0,.45)}}
.card{{position:absolute;right:24px;bottom:{TB+16+66+14}px;z-index:20;border-radius:14px}}
.slatecard{{background:{P["board"]};background-image:{noise(.08,(1,1,1))};border:1px solid {P["line"]};color:{P["chalk"]};box-shadow:0 16px 36px rgba(0,0,0,.45)}}
.papercard{{background:{P["paper"]};color:{P["pen"]};box-shadow:0 16px 36px rgba(0,0,0,.45);background-image:repeating-linear-gradient(transparent 0 27px,#D9E2EE 27px 28px)}}
.lab{{font:700 11px 'Space Mono',monospace;letter-spacing:.08em;text-transform:uppercase;color:{P["muted"]}}}
.pill{{height:34px;padding:0 14px;border-radius:999px;display:inline-flex;align-items:center;font:700 13.5px 'Atkinson Hyperlegible';white-space:nowrap;border:1.5px solid {P["pen"]}55;color:{P["pen"]};background:#fff8}}
.pill.p{{background:{P["pen"]};color:{P["paper"]};border-color:{P["pen"]}}}
.thumb{{position:absolute;z-index:40;transform:rotate(6deg);border-radius:8px;overflow:hidden;box-shadow:0 10px 22px rgba(0,0,0,.5);border:3px solid {P["chalk"]}}}
.thumb svg{{display:block}}
.tname{{position:absolute;z-index:41;font:700 11px 'Space Mono',monospace;background:{P["slate"]};color:{P["chalk"]};padding:3px 7px;border-radius:5px;border:1px solid {P["line"]}}}
.badge{{position:absolute;z-index:42;width:22px;height:22px;border-radius:50%;background:{P["yellow"]};color:{P["slate"]};font:700 16px/21px 'Atkinson Hyperlegible';text-align:center}}
'''
def puck(live=False): return f'<div class="puck{" live" if live else ""}">{mark(36)}</div>'
SL=[("JPG","Convert",-90),("PDF","Convert",-45),("WebP","Convert",0),("Compress","Edit",45),("More","All 61",90),("1 MB","Fit under",135),("100 KB","Fit under",180),("50 KB","Fit under",225)]
def wheel_svg(hover="100 KB"):
    pad=60; o=R1+pad; S=2*o; s=[]
    s.append(f'<svg width="{S}" height="{S}" viewBox="0 0 {S} {S}" style="position:absolute;left:{CX-o}px;top:{CY-o}px;z-index:25;overflow:visible">')
    s.append(f'''<defs><filter id="ds" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#000" flood-opacity=".5"/></filter>
<filter id="chalk"><feTurbulence type="fractalNoise" baseFrequency="1.2" numOctaves="2" seed="3"/><feDisplacementMap in="SourceGraphic" scale="2.2"/></filter>
<filter id="grain" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".9" numOctaves="2" result="t"/><feColorMatrix in="t" values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 .055 0" result="n"/><feComposite in="n" in2="SourceGraphic" operator="in" result="m"/><feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="m"/></feMerge></filter></defs>''')
    g=2.0
    s.append('<g filter="url(#ds)">')
    for name,sub,c in SL:
        on=name==hover; r1=R1+12 if on else R1
        s.append(f'<path d="{sector(o,o,R0,r1,c-22.5+g,c+22.5-g)}" fill="{P["yellow"] if on else P["board"]}" stroke="{P["yellow"] if on else P["line"]}" stroke-width="1.5" stroke-linejoin="round" filter="url(#grain)"/>')
    s.append('</g>')
    # chalk inner guide ring on each segment
    for name,sub,c in SL:
        on=name==hover
        if not on: s.append(f'<path d="{arc(o,o,R1-10,c-22.5+5,c+22.5-5)}" fill="none" stroke="{P["chalk"]}" stroke-opacity=".28" stroke-width="1.2" stroke-dasharray="7 5" filter="url(#chalk)"/>')
        lx,ly=pt(o,o,(R0+R1)/2+(4 if on else 0),c)
        col=P["slate"] if on else P["chalk"]; sc=P["slate"] if on else P["muted"]
        isz=name[0].isdigit()
        fam="Space Mono" if isz else "Atkinson Hyperlegible"; fs=20 if isz else (19 if name!="Compress" else 17)
        s.append(f'<text x="{lx:.1f}" y="{ly+2:.1f}" text-anchor="middle" font-family="{fam}" font-weight="700" font-size="{fs}" fill="{col}">{name}</text>')
        s.append(f'<text x="{lx:.1f}" y="{ly+19:.1f}" text-anchor="middle" font-family="Space Mono" font-size="10" letter-spacing="1" fill="{sc}" fill-opacity="{1 if on else .95}">{sub.upper()}</text>')
    # puck centre
    s.append(f'<circle cx="{o}" cy="{o}" r="{R0-14}" fill="{P["slate"]}" stroke="#0F1614" filter="url(#ds)"/>')
    s.append(f'<circle cx="{o}" cy="{o}" r="{R0-14}" fill="{P["slate"]}" filter="url(#grain)"/>')
    s.append(f'<circle cx="{o}" cy="{o}" r="{R0-26}" fill="none" stroke="{P["chalk"]}" stroke-opacity=".45" stroke-width="1.4" stroke-dasharray="10 4 3 4" filter="url(#chalk)"/>')
    s.append(f'<g transform="translate({o-30},{o-30})">{mark(60)}</g>')
    s.append('</svg>'); return "".join(s)
def build(state):
    css,exp=explorer(True,"drag" if state=="wheel" else ("done" if state=="done" else "idle"))
    body=exp
    if state=="idle": body+=puck()
    if state=="wheel":
        body+=puck(True)+wheel_svg()
        body+=f'<div class="fr" style="position:absolute;z-index:30;left:{CX-150}px;top:{CY-R1-62}px;width:300px;text-align:center;color:{P["yellow"]};font-size:21px">makes photo-100kb.jpg</div>'
        body+=f'<svg style="position:absolute;z-index:30;left:{CX-96}px;top:{CY-R1-30}px" width="192" height="10"><path d="M2,6 Q60,1 120,5 T190,4" fill="none" stroke="{P["yellow"]}" stroke-width="2" stroke-linecap="round" opacity=".8"/></svg>'
        cx,cy=978,540
        body+=f'<div class="thumb" style="left:{cx-118}px;top:{cy+18}px">{photo_svg(96,72)}</div><div class="tname" style="left:{cx-122}px;top:{cy+98}px">photo.png</div><div class="badge" style="left:{cx-34}px;top:{cy+8}px">+</div>'
        body+=CURSOR.replace('class="cur"',f'class="cur" style="left:{cx}px;top:{cy}px"')
    if state=="progress":
        body+=puck(True)+f'''<div class="card slatecard" style="width:330px;padding:18px 18px 16px">
<div style="display:flex;justify-content:space-between;align-items:center"><span class="lab">Working · 1 file</span><span class="mono" style="font-size:13px;color:{P["chalk"]}">0:01</span></div>
<div class="ui" style="font-weight:700;font-size:19px;margin:8px 0 3px">Shrinking to fit 100 KB</div>
<div class="mono" style="font-size:12px;color:{P["muted"]}">photo.png → photo-100kb.jpg</div>
<svg width="294" height="16" style="display:block;margin:14px 0 10px"><path d="M3,8 L291,8" stroke="{P["chalk"]}" stroke-opacity=".25" stroke-width="8" stroke-linecap="round"/><path d="M3,8 L172,8" stroke="{P["yellow"]}" stroke-width="8" stroke-linecap="round"/></svg>
<div style="display:flex;justify-content:space-between;align-items:center"><span class="mono" style="font-size:12px;color:{P["muted"]}">58%</span><span class="ui" style="height:32px;padding:0 16px;border-radius:99px;border:1.5px solid {P["chalk"]}66;display:inline-flex;align-items:center;font-weight:700;font-size:13.5px">Cancel</span></div></div>'''
    if state=="done":
        body+=puck(True)+f'''<div class="card papercard" style="width:386px;padding:18px 20px 18px">
<div style="display:flex;align-items:center;gap:10px"><span class="fr" style="font-size:30px;font-weight:500;line-height:1">Done.</span><span class="mono" style="font-size:11px;letter-spacing:.06em;background:{P["pen"]};color:{P["paper"]};padding:3px 8px;border-radius:99px">UNDER 100 KB</span><span style="margin-left:auto;font-size:14px;opacity:.6">✕</span></div>
<div class="mono" style="font-size:13px;margin-top:10px;font-weight:700">photo-100kb.jpg</div>
<div class="ui" style="font-size:13px;opacity:.78">Saved next to photo.png. Original unchanged.</div>
<div style="display:flex;align-items:center;gap:12px;margin:14px 0 16px">
<span class="mono" style="font-size:20px;position:relative;white-space:nowrap;opacity:.7">2.4 MB<svg style="position:absolute;left:-3px;top:11px" width="82" height="8"><path d="M1,5 Q40,1 80,4" stroke="{P["pink"]}" stroke-width="3" fill="none" stroke-linecap="round"/></svg></span>
<span class="ui" style="font-size:20px;opacity:.6">→</span>
<span class="mono" style="font-size:40px;font-weight:700;white-space:nowrap;line-height:1;background:linear-gradient(transparent 52%,{P["yellow"]} 52%,{P["yellow"]} 92%,transparent 92%);padding:0 4px">96 KB</span></div>
<div style="display:flex;gap:6px"><span class="pill p">Open</span><span class="pill">Show in Explorer</span><span class="pill">Copy</span><span class="pill">Undo</span></div></div>'''
    return page("Slate · "+state,FONTS,CSS+css,body,WALL,True)
PAGES={s:(lambda s=s:build(s)) for s in ["idle","wheel","progress","done"]}
CROP=(CX-R1-130,CY-R1-80,2*R1+200,850-(CY-R1-80))
