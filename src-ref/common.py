import math
W,H,TB=1440,900,48
NOISE=("url(\"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='220' height='220'>"
 "<filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.85' numOctaves='2' stitchTiles='stitch'/>"
 "<feColorMatrix values='0 0 0 0 %s  0 0 0 0 %s  0 0 0 0 %s  0 0 0 %s 0'/></filter><rect width='100%%' height='100%%' filter='url(%%23n)'/></svg>\")")
def noise(op=.06,c=(0,0,0)): return NOISE%(c[0],c[1],c[2],op)

def pt(cx,cy,r,a):
    t=math.radians(a); return cx+r*math.cos(t), cy+r*math.sin(t)
def sector(cx,cy,r0,r1,a0,a1):
    x0,y0=pt(cx,cy,r1,a0); x1,y1=pt(cx,cy,r1,a1); x2,y2=pt(cx,cy,r0,a1); x3,y3=pt(cx,cy,r0,a0)
    lg=1 if (a1-a0)>180 else 0
    if r0<=0: return f"M{cx:.1f},{cy:.1f} L{x0:.1f},{y0:.1f} A{r1},{r1} 0 {lg} 1 {x1:.1f},{y1:.1f} Z"
    return f"M{x0:.1f},{y0:.1f} A{r1},{r1} 0 {lg} 1 {x1:.1f},{y1:.1f} L{x2:.1f},{y2:.1f} A{r0},{r0} 0 {lg} 0 {x3:.1f},{y3:.1f} Z"
def arc(cx,cy,r,a0,a1):
    x0,y0=pt(cx,cy,r,a0); x1,y1=pt(cx,cy,r,a1); lg=1 if (a1-a0)>180 else 0
    return f"M{x0:.1f},{y0:.1f} A{r},{r} 0 {lg} 1 {x1:.1f},{y1:.1f}"

# sample photo thumbnail (lake at dusk) - an svg string sized by viewBox 0 0 120 90
def photo_svg(w=120,h=90,cls=""):
    return f'''<svg class="{cls}" width="{w}" height="{h}" viewBox="0 0 120 90" preserveAspectRatio="xMidYMid slice"><defs><linearGradient id="sk{w}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5D7891"/><stop offset=".55" stop-color="#C9A98C"/><stop offset="1" stop-color="#E8C39A"/></linearGradient></defs>
<rect width="120" height="90" fill="url(#sk{w})"/><circle cx="84" cy="44" r="7" fill="#F6E2C2"/>
<path d="M0,52 L18,38 L30,46 L46,30 L62,44 L74,36 L92,48 L108,40 L120,46 L120,60 L0,60Z" fill="#46566A"/>
<path d="M0,56 L22,48 L40,54 L60,46 L84,54 L104,50 L120,54 L120,62 L0,62Z" fill="#2F3B4A"/>
<rect y="60" width="120" height="30" fill="#3E5366"/><rect y="62" x="72" width="24" height="2" fill="#E8C39A" opacity=".6"/><rect y="67" x="76" width="16" height="1.5" fill="#E8C39A" opacity=".45"/><rect y="72" x="79" width="10" height="1.2" fill="#E8C39A" opacity=".3"/></svg>'''
def trip_svg(w=48,h=36):
    return f'''<svg width="{w}" height="{h}" viewBox="0 0 120 90" preserveAspectRatio="xMidYMid slice"><rect width="120" height="90" fill="#9DB7B0"/><rect y="50" width="120" height="40" fill="#D9C7A3"/><path d="M0,50 Q30,40 60,48 T120,46 L120,52 L0,52Z" fill="#6E9A92"/><circle cx="28" cy="24" r="9" fill="#F3E9D2"/></svg>'''
CURSOR='''<svg class="cur" width="22" height="32" viewBox="0 0 22 32"><path d="M1.5,1.5 L1.5,25 L7.2,19.6 L11,28.6 L14.6,27 L10.9,18.2 L18.6,18.2 Z" fill="#fff" stroke="#000" stroke-width="1.4" stroke-linejoin="round"/></svg>'''

def wallpaper(sky0,sky1,h1,h2,h3,glow="#ffffff",gop=0):
    return f'''<svg class="wall" width="{W}" height="{H}" viewBox="0 0 1440 900" preserveAspectRatio="none"><defs><linearGradient id="wsky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{sky0}"/><stop offset="1" stop-color="{sky1}"/></linearGradient></defs>
<rect width="1440" height="900" fill="url(#wsky)"/>
<path d="M0,560 C140,500 220,470 330,505 C430,535 520,430 640,420 C760,410 820,500 930,480 C1060,455 1120,380 1240,400 C1330,415 1390,470 1440,460 L1440,900 L0,900Z" fill="{h1}"/>
<path d="M0,650 C160,600 300,620 420,590 C560,555 650,640 800,620 C930,602 1030,560 1160,585 C1280,608 1360,640 1440,620 L1440,900 L0,900Z" fill="{h2}"/>
<path d="M0,760 C200,720 360,745 520,715 C700,682 860,750 1040,730 C1200,712 1330,690 1440,705 L1440,900 L0,900Z" fill="{h3}"/></svg>'''

# ---------- Windows 11 chrome -----------
def taskbar(dark):
    bg="rgba(32,32,32,.86)" if dark else "rgba(243,243,243,.88)"
    fg="#FFFFFF" if dark else "#1A1A1A"; line="rgba(255,255,255,.08)" if dark else "rgba(0,0,0,.08)"
    win="#4CC2FF" if dark else "#0067C0"
    ico=lambda inner,active=False:f'<div class="tbi">{inner}{"<i></i>" if active else ""}</div>'
    start=f'<svg width="22" height="22" viewBox="0 0 22 22"><rect x="1" y="1" width="9.4" height="9.4" fill="{win}"/><rect x="11.6" y="1" width="9.4" height="9.4" fill="{win}"/><rect x="1" y="11.6" width="9.4" height="9.4" fill="{win}"/><rect x="11.6" y="11.6" width="9.4" height="9.4" fill="{win}"/></svg>'
    folder='<svg width="24" height="22" viewBox="0 0 24 22"><path d="M1,4 Q1,2 3,2 L9,2 L11,4.5 L21,4.5 Q23,4.5 23,6.5 L23,8 L1,8Z" fill="#E8A92A"/><rect x="1" y="7" width="22" height="13.5" rx="2" fill="#FFC83D"/></svg>'
    browser='<svg width="22" height="22" viewBox="0 0 22 22"><circle cx="11" cy="11" r="10" fill="#1F8A70"/><path d="M4,13 Q8,5 15,7 Q19,8.5 18,12 L10,12 Q10,16 16,16 Q12,20 7,18 Q3,16 4,13Z" fill="#7DD3B0"/></svg>'
    mail='<svg width="22" height="18" viewBox="0 0 22 18"><rect x="1" y="1" width="20" height="16" rx="2.5" fill="#2F6FC9"/><path d="M2,3 L11,10 L20,3" fill="none" stroke="#CFE2FF" stroke-width="1.6"/></svg>'
    store='<svg width="22" height="22" viewBox="0 0 22 22"><path d="M3,7 L19,7 L18,20 L4,20Z" fill="#3A3A46"/><path d="M7.5,7 Q7.5,2.5 11,2.5 Q14.5,2.5 14.5,7" fill="none" stroke="#3A3A46" stroke-width="1.6"/><rect x="7" y="10" width="3.4" height="3.4" fill="#F25022"/><rect x="11.4" y="10" width="3.4" height="3.4" fill="#7FBA00"/><rect x="7" y="14.4" width="3.4" height="3.4" fill="#00A4EF"/><rect x="11.4" y="14.4" width="3.4" height="3.4" fill="#FFB900"/></svg>'
    term=f'<svg width="22" height="20" viewBox="0 0 22 20"><rect x="1" y="1" width="20" height="18" rx="3" fill="#2B2B2B" stroke="#555" /><path d="M5,7 L8.5,10 L5,13" fill="none" stroke="#fff" stroke-width="1.6"/><path d="M10,13.5 L15,13.5" stroke="#fff" stroke-width="1.6"/></svg>'
    gear='<svg width="22" height="22" viewBox="0 0 22 22"><circle cx="11" cy="11" r="7.5" fill="none" stroke="#8A8A8A" stroke-width="3.5" stroke-dasharray="3.2 2.6"/><circle cx="11" cy="11" r="5.5" fill="#8A8A8A"/><circle cx="11" cy="11" r="2.4" fill="#DADADA"/></svg>'
    search=f'<div class="tbsearch"><svg width="14" height="14" viewBox="0 0 14 14"><circle cx="6" cy="6" r="4.6" fill="none" stroke="{fg}" stroke-width="1.4"/><path d="M9.4,9.4 L13,13" stroke="{fg}" stroke-width="1.4"/></svg><span>Search</span></div>'
    tray_c=fg
    tray=f'''<div class="tray"><svg width="12" height="12" viewBox="0 0 12 12"><path d="M2,8 L6,4 L10,8" fill="none" stroke="{tray_c}" stroke-width="1.3"/></svg>
<div class="lang"><div>ENG</div><div>IN</div></div>
<div class="sysic"><svg width="16" height="14" viewBox="0 0 16 14"><path d="M1,5 Q8,-1.5 15,5" fill="none" stroke="{tray_c}" stroke-width="1.3"/><path d="M3.5,7.6 Q8,3.6 12.5,7.6" fill="none" stroke="{tray_c}" stroke-width="1.3"/><path d="M6,10.2 Q8,8.6 10,10.2" fill="none" stroke="{tray_c}" stroke-width="1.3"/><circle cx="8" cy="12.4" r="1.1" fill="{tray_c}"/></svg>
<svg width="16" height="14" viewBox="0 0 16 14"><path d="M1.5,5 L4.5,5 L8,2 L8,12 L4.5,9 L1.5,9Z" fill="none" stroke="{tray_c}" stroke-width="1.2"/><path d="M10.5,4.5 Q12.3,7 10.5,9.5 M12.5,3 Q15.3,7 12.5,11" fill="none" stroke="{tray_c}" stroke-width="1.2"/></svg>
<svg width="22" height="12" viewBox="0 0 22 12"><rect x=".7" y=".7" width="18" height="10.6" rx="2" fill="none" stroke="{tray_c}" stroke-width="1.2"/><rect x="2.6" y="2.6" width="11" height="6.8" rx=".8" fill="{tray_c}"/><rect x="19.6" y="3.8" width="1.6" height="4.4" rx=".5" fill="{tray_c}"/></svg></div>
<div class="clock"><div>9:41 PM</div><div>01-12-2026</div></div>
<svg width="16" height="16" viewBox="0 0 16 16"><path d="M4,11 L4,7 Q4,3 8,3 Q12,3 12,7 L12,11 L13.2,12.4 L2.8,12.4Z M6.5,13.6 Q8,15.4 9.5,13.6" fill="none" stroke="{tray_c}" stroke-width="1.2"/></svg></div>'''
    css=f'''.taskbar{{position:absolute;left:0;right:0;bottom:0;height:{TB}px;background:{bg};backdrop-filter:blur(30px);border-top:1px solid {line};color:{fg};font-family:'Noto Sans',sans-serif;z-index:5}}
.tbc{{position:absolute;left:50%;top:0;height:48px;transform:translateX(-50%);display:flex;align-items:center;gap:4px}}
.tbi{{width:40px;height:40px;border-radius:5px;display:grid;place-items:center;position:relative}}
.tbi i{{position:absolute;bottom:2px;left:50%;width:16px;margin-left:-8px;height:3px;border-radius:3px;background:{win}}}
.tbi.act{{background:{"rgba(255,255,255,.07)" if dark else "rgba(255,255,255,.7)"}}}
.tbsearch{{height:32px;width:190px;border-radius:16px;background:{"rgba(255,255,255,.06)" if dark else "#fff"};border:1px solid {line};display:flex;align-items:center;gap:9px;padding:0 13px;font-size:13px;color:{"#c8c8c8" if dark else "#5a5a5a"};margin:0 4px}}
.tray{{position:absolute;right:10px;top:0;height:48px;display:flex;align-items:center;gap:12px;font-size:12px}}
.lang{{text-align:center;line-height:15px;font-size:11.5px}} .sysic{{display:flex;gap:9px;align-items:center;padding:6px 6px;border-radius:5px}}
.clock{{text-align:right;line-height:16px;font-size:12px;padding-right:4px}}
.peek{{position:absolute;right:0;top:8px;bottom:8px;width:6px;border-left:1px solid {"rgba(255,255,255,.22)" if dark else "rgba(0,0,0,.22)"}}}'''
    html=f'''<div class="taskbar"><div class="tbc">{ico(start)}{search}{ico(folder,True).replace('class="tbi"','class="tbi act"')}{ico(browser,True)}{ico(mail)}{ico(store)}{ico(term)}{ico(gear)}</div>{tray}<div class="peek"></div></div>'''
    return css,html

def fileicon(kind):
    if kind=="photo": return f'<div class="th">{photo_svg(52,39)}</div>'
    if kind=="photo2": return f'<div class="th">{photo_svg(52,39)}</div>'
    if kind=="trip": return f'<div class="th">{trip_svg(52,39)}</div>'
    if kind=="mp4": return '<div class="th vid"><svg width="52" height="39" viewBox="0 0 52 39"><rect width="52" height="39" fill="#2A2522"/><path d="M0,28 Q14,20 26,26 T52,22 L52,39 L0,39Z" fill="#6B4A3A"/><circle cx="26" cy="18" r="8" fill="rgba(0,0,0,.45)" stroke="#fff" stroke-width="1"/><path d="M23.5,14 L30,18 L23.5,22Z" fill="#fff"/></svg></div>'
    if kind=="m4a": return '<div class="th doc"><svg width="40" height="40" viewBox="0 0 40 40"><rect x="2" y="2" width="36" height="36" rx="6" fill="#E8603C"/><path d="M15,28 L15,12 L28,9 L28,25" fill="none" stroke="#fff" stroke-width="2.4"/><circle cx="12.5" cy="28" r="3.5" fill="#fff"/><circle cx="25.5" cy="25" r="3.5" fill="#fff"/></svg></div>'
    col={"pdf":"#C8342B","docx":"#2B5FB4","zip":"#8A6D1E"}[kind]
    return f'<div class="th doc"><svg width="38" height="46" viewBox="0 0 38 46"><path d="M2,2 L26,2 L36,12 L36,44 L2,44Z" fill="#fff" stroke="#BDBDBD"/><path d="M26,2 L26,12 L36,12" fill="#EDEDED" stroke="#BDBDBD"/><rect x="0" y="26" width="28" height="12" rx="2" fill="{col}"/><text x="14" y="35" font-family="Noto Sans" font-size="8" font-weight="700" fill="#fff" text-anchor="middle">{kind.upper()}</text></svg></div>'

def explorer(dark,state,left=72,top=70,w=860,h=580,dragname="photo.png",extra=()):
    # state: idle | drag | done
    bg="#202020" if dark else "#F3F3F3"; pane="#191919" if dark else "#FFFFFF"; fg="#FFFFFF" if dark else "#1B1B1B"
    mut="#A8A8A8" if dark else "#5F5F5F"; line="#2E2E2E" if dark else "#E5E5E5"; sel="#2D3B4A" if dark else "#CCE4F7"; selb="#5BA3E0" if dark else "#99C9EF"
    hov="#2A2A2A" if dark else "#F0F0F0"
    files=[("intro.mp4","MP4 File","20.3 MB","mp4"),("notes.docx","Microsoft Word Document","42 KB","docx"),("photo.png","PNG File","2.4 MB","photo")]
    if state=="done": files.append(("photo-100kb.jpg","JPG File","96 KB","photo2"))
    files+=[("resume.pdf","PDF Document","186 KB","pdf")]+list(extra)+[("trip.jpg","JPG File","254 KB","trip")]
    tiles=""
    for n,t,s,k in files:
        cls="tile"
        if state=="drag" and n==dragname: cls+=" sel dragsrc"
        if state=="done" and n=="photo-100kb.jpg": cls+=" sel"
        tiles+=f'<div class="{cls}">{fileicon(k)}<div class="meta"><div class="fn">{n}</div><div class="ft">{t}</div><div class="ft">{s}</div></div></div>'
    nitems=len(files)
    dsz=[f[2] for f in files if f[0]==dragname]; dsz=dsz[0] if dsz else "2.4 MB"
    selinfo={"idle":"","drag":"1 item selected&nbsp;&nbsp;"+dsz,"done":"1 item selected&nbsp;&nbsp;96 KB"}[state]
    side=[("Home","home"),("Gallery","gal"),None,("Desktop","d"),("Downloads","dl"),("Documents","doc"),("Pictures","pic"),("Music","m"),("Videos","v"),None,("This PC","pc")]
    sidehtml=""
    for s in side:
        if s is None: sidehtml+='<div class="sep"></div>'; continue
        on=' on' if s[0]=="Pictures" else ''
        ic={"home":"#8E8E8E","gal":"#3C9CDB","d":"#4A90D9","dl":"#2E9E6A","doc":"#6D7B8D","pic":"#3BA2E0","m":"#E0533B","v":"#8C5BD6","pc":"#5E7A93"}[s[1]]
        sidehtml+=f'<div class="si{on}"><span class="sic" style="background:{ic}"></span>{s[0]}</div>'
        if s[0]=="Pictures": sidehtml+='<div class="si sub on2"><span class="sic" style="background:#FFC83D"></span>Sample files</div>'
    css=f'''.exp{{position:absolute;left:{left}px;top:{top}px;width:{w}px;height:{h}px;background:{bg};border:1px solid {"#3A3A3A" if dark else "#D0D0D0"};border-radius:8px;box-shadow:0 18px 50px rgba(0,0,0,.32);overflow:hidden;font-family:'Noto Sans',sans-serif;color:{fg};font-size:12.5px;z-index:2}}
.exp .tabs{{height:40px;display:flex;align-items:flex-end;padding-left:8px;background:{"#1C1C1C" if dark else "#E9E9E9"}}}
.exp .tab{{height:32px;width:220px;background:{bg};border-radius:7px 7px 0 0;display:flex;align-items:center;gap:8px;padding:0 12px;font-size:12px}}
.exp .tab .x{{margin-left:auto;color:{mut}}} .exp .plus{{margin:0 0 8px 10px;color:{mut};font-size:16px}}
.exp .wc{{position:absolute;right:0;top:0;display:flex}} .exp .wc span{{width:46px;height:32px;display:grid;place-items:center;color:{fg};font-size:13px}}
.exp .addr{{height:44px;display:flex;align-items:center;gap:6px;padding:0 10px;border-bottom:1px solid {line}}}
.exp .nb{{width:30px;height:30px;display:grid;place-items:center;color:{mut};font-size:15px}}
.exp .crumb{{flex:1;height:30px;border-radius:4px;background:{pane};border:1px solid {line};display:flex;align-items:center;padding:0 10px;gap:8px;color:{fg}}}
.exp .crumb b{{font-weight:400;color:{mut}}}
.exp .srch{{width:200px;height:30px;border-radius:4px;background:{pane};border:1px solid {line};display:flex;align-items:center;padding:0 10px;color:{mut}}}
.exp .cmd{{height:44px;display:flex;align-items:center;gap:16px;padding:0 14px;border-bottom:1px solid {line};color:{fg}}}
.exp .cmd .vs{{width:1px;height:22px;background:{line}}}
.exp .cmd .new{{display:flex;align-items:center;gap:6px}}
.exp .body{{position:absolute;top:128px;bottom:26px;left:0;right:0;display:flex}}
.exp .side{{width:190px;padding:8px 6px;border-right:1px solid {line}}}
.exp .si{{height:30px;display:flex;align-items:center;gap:10px;padding:0 10px;border-radius:4px}} .exp .si.sub{{padding-left:28px}}
.exp .si.on2{{background:{hov}}} .exp .sic{{width:14px;height:12px;border-radius:2px;display:inline-block}}
.exp .sep{{height:1px;background:{line};margin:6px 8px}}
.exp .main{{flex:1;background:{pane};padding:14px 16px;display:grid;grid-template-columns:repeat(3,1fr);grid-auto-rows:66px;gap:6px 10px;align-content:start}}
.exp .tile{{display:flex;align-items:center;gap:12px;padding:6px 8px;border-radius:4px;border:1px solid transparent}}
.exp .tile.sel{{background:{sel};border-color:{selb}}} .exp .tile.dragsrc{{opacity:.55}}
.exp .th{{width:56px;height:46px;display:grid;place-items:center}} .exp .th svg{{border-radius:2px;box-shadow:0 1px 2px rgba(0,0,0,.25)}} .exp .th.doc svg{{box-shadow:none}}
.exp .fn{{font-size:13px;color:{fg}}} .exp .ft{{font-size:11.5px;color:{mut};line-height:16px}}
.exp .status{{position:absolute;left:0;right:0;bottom:0;height:26px;display:flex;align-items:center;gap:18px;padding:0 14px;font-size:11.5px;color:{mut};background:{bg}}}'''
    html=f'''<div class="exp"><div class="tabs"><div class="tab"><span class="sic" style="background:#FFC83D;width:16px;height:13px;border-radius:2px;display:inline-block"></span>Sample files<span class="x">✕</span></div><span class="plus">+</span>
<div class="wc"><span>—</span><span>☐</span><span>✕</span></div></div>
<div class="addr"><span class="nb">←</span><span class="nb">→</span><span class="nb">↑</span><span class="nb">⟳</span><div class="crumb"><b>›</b> This PC <b>›</b> Pictures <b>›</b> Sample files</div><div class="srch">Search Sample files</div></div>
<div class="cmd"><span class="new"><b style="font-size:15px;font-weight:400">⊕</b> New ▾</span><span class="vs"></span><span>✂</span><span>⧉</span><span>⎘</span><span>Aa</span><span>⇪</span><span>⌫</span><span class="vs"></span><span>⇅ Sort ▾</span><span>☷ View ▾</span><span style="margin-left:auto">⋯</span></div>
<div class="body"><div class="side">{sidehtml}</div><div class="main">{tiles}</div></div>
<div class="status"><span>{nitems} items</span><span>{selinfo}</span><span style="margin-left:auto">Sample data for the mockup</span></div></div>'''
    return css,html

def page(title,fonts,css,body,wall,dark):
    tcss,thtml=taskbar(dark)
    return f'''<!doctype html><html><head><meta charset="utf-8"><title>{title}</title><link rel="preconnect" href="https://fonts.googleapis.com"><link href="https://fonts.googleapis.com/css2?family=Noto+Sans:wght@400;600;700&{fonts}&display=swap" rel="stylesheet">
<style>*{{box-sizing:border-box;margin:0;padding:0}} body{{width:{W}px;height:{H}px;overflow:hidden;position:relative;font-family:'Noto Sans',sans-serif}}
.wall{{position:absolute;inset:0}} .grain{{position:absolute;inset:0;background-image:{noise(.08)};mix-blend-mode:multiply;pointer-events:none}}
.cur{{position:absolute;z-index:50;filter:drop-shadow(0 1px 1.5px rgba(0,0,0,.35))}}
{tcss}
{css}</style></head><body>{wall}<div class="grain"></div>{body}{thtml}</body></html>'''
