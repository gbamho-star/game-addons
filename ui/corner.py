# Draws ui/corner.png: one animated character per row, 12 frames each.
import math,sys
from PIL import Image, ImageDraw
N,G,Z=12,32,3
INK=(38,30,42)
def shade(c,k): return tuple(max(0,min(255,int(v*k))) for v in c)
class F:
    def __init__(s,bg):
        s.i=Image.new('RGB',(G,G),bg); s.d=ImageDraw.Draw(s.i)
    def e(s,x0,y0,x1,y1,c,o=INK): s.d.ellipse((x0,y0,x1,y1),fill=c,outline=o)
    def r(s,x0,y0,x1,y1,c): s.d.rectangle((x0,y0,x1,y1),fill=c)
    def p(s,pts,c,o=INK): s.d.polygon(pts,fill=c,outline=o)
    def l(s,pts,c=INK,w=1): s.d.line(pts,fill=c,width=w)
    def dot(s,x,y,c=INK):
        if 0<=x<G and 0<=y<G: s.i.putpixel((int(x),int(y)),c)
def stars(f,t,seed=0,c=(255,255,255)):
    for k in range(9):
        x=(k*13+seed*7+5)%G; y=(k*k*5+k*9+3+seed)%G
        if (k+t//2)%4: f.dot(x,y,c)
def body(f,c,dy=0,belly=None):
    f.e(8,20+dy,23,38,c)
    if belly: f.e(12,24+dy,19,38,belly,belly)
def head(f,c,dx=0,dy=0,ears='cat',inner=(255,170,180),muzzle=None):
    x,y=dx,dy
    if ears=='cat':
        f.p([(7+x,14+y),(7+x,4+y),(14+x,9+y)],c); f.p([(24+x,14+y),(24+x,4+y),(17+x,9+y)],c)
        f.p([(9+x,10+y),(9+x,7+y),(11+x,9+y)],inner,inner); f.p([(22+x,10+y),(22+x,7+y),(20+x,9+y)],inner,inner)
    if ears=='round':
        f.e(7+x,5+y,12+x,10+y,c); f.e(19+x,5+y,24+x,10+y,c)
    f.e(6+x,7+y,25+x,22+y,c)
    if muzzle: f.e(11+x,14+y,20+x,21+y,muzzle,muzzle)
def eyes(f,dx=0,dy=0,mode='open',c=INK):
    for x in(11,20):
        X,Y=x+dx,13+dy
        if mode=='open': f.r(X-1,Y-1,X,Y+1,c); f.dot(X-1,Y-1,(255,255,255))
        elif mode=='shut': f.l([(X-1,Y+1),(X+1,Y+1)],c)
        elif mode=='happy': f.dot(X-2,Y+1,c); f.dot(X-1,Y,c); f.dot(X,Y,c); f.dot(X+1,Y+1,c)
def mouth(f,dx=0,dy=0,open_=False,c=INK,nose=(240,120,140)):
    f.r(15+dx,16+dy,16+dx,16+dy,nose)
    if open_: f.r(14+dx,18+dy,17+dx,19+dy,(190,50,70))
    else:
        for x,y in((13,18),(14,18),(15,17),(16,17),(17,18),(18,18)): f.dot(x+dx,y+dy,c)
def whisk(f,dx=0,dy=0,c=INK):
    for y in(16,18):
        f.l([(4+dx,y+dy),(7+dx,y+dy)],c); f.l([(24+dx,y+dy),(27+dx,y+dy)],c)
def wave(t,n=N): return math.sin(2*math.pi*t/n)
def blink(t): return 'shut' if t in(10,) else 'open'
O=(246,160,70); W=(245,240,232); K=(66,62,82); GR=(150,158,175); BR=(176,120,78)

def orange(t):
    f=F((120,205,235)); body(f,O,0,W)
    a=[0,-1,-2,-1][t%4]
    f.e(23+a,10-a//2,28+a,15-a//2,O); f.l([(22,24),(25+a,15)],O,3)
    head(f,O,0,0,muzzle=W)
    for x in(14,16,18): f.l([(x-1,8),(x-1,10)],shade(O,.7))
    eyes(f,0,0,'happy' if t in(4,5,6,7) else 'open'); mouth(f,open_=t in(4,5,6,7)); whisk(f); return f
def night(t):
    f=F((36,34,84)); stars(f,t); f.e(22,1,29,8,(255,236,160),(255,236,160)); f.e(20,0,26,6,(36,34,84),(36,34,84))
    b=int(round(2*wave(t))); f.l([(23,30),(27,26),(27+b,20)],K,2); body(f,K); head(f,K,inner=(120,90,130))
    for x in(11,20):
        if t==10: f.l([(x-1,14),(x+1,14)],(255,220,90))
        else: f.r(x-1,12,x+1,14,(255,220,90)); f.r(x,12,x,14,INK)
    mouth(f,c=(200,190,215)); whisk(f,c=(140,135,165)); return f
def music(t):
    f=F([(255,140,170),(255,150,120)][t//3%2]); d=[0,1,1][t%3]; s=[-1,0,1,0][t//3]
    body(f,GR,0,W); head(f,GR,s,d,muzzle=W)
    f.d.arc((5+s,2+d,26+s,20+d),180,360,fill=INK,width=2); f.r(3+s,11+d,7+s,17+d,(70,120,255)); f.r(24+s,11+d,28+s,17+d,(70,120,255))
    eyes(f,s,d,'happy'); mouth(f,s,d,t%6<2)
    y=8-(t%6); c=(255,255,255); X=28 if t<6 else 2; f.r(X,y,X,y+3,c); f.r(X-1,y+3,X,y+4,c); f.dot(X+1,y,c); return f
def sleepy(t):
    f=F((70,82,140)); stars(f,t,3,(170,180,230)); h=1 if wave(t)>0 else 0
    f.e(1,24,30,36,(240,200,120)); f.e(6,15-h,28,30,W); f.l([(27,26),(29,23),(26,21)],W,2)
    f.p([(4,20),(4,13),(9,16)],W); f.p([(17,20),(17,13),(12,16)],W); f.e(3,15,18,27,W)
    f.l([(6,21),(8,21)]); f.l([(13,21),(15,21)]); f.r(10,23,11,23,(240,120,140))
    f.d.arc((8,23,13,26),0,180,fill=INK)
    for k in range(2):
        q=(t+k*6)%12; x,y=18+q//2+k,13-q; f.l([(x,y),(x+3,y),(x,y+3),(x+3,y+3)],(255,255,255)) if q<11 else None
    return f
def gamer(t):
    f=F([(60,30,110),(70,30,130),(90,35,140),(70,30,130)][t//3]); body(f,BR); head(f,BR,0,-1,muzzle=W)
    f.d.arc((5,1,26,19),180,360,fill=(40,230,160),width=2); f.r(4,10,7,15,(40,230,160)); f.r(24,10,27,15,(40,230,160)); f.l([(6,16),(9,19)],(40,230,160))
    eyes(f,[-1,0,1,0][t//3],0,blink(t)); mouth(f,0,-1)
    f.d.rounded_rectangle((7,22,24,29),3,fill=(235,238,245),outline=INK); a=t%2
    f.r(10,24,10,26,INK); f.r(9,25,11,25,INK); f.r(20,24,20,24,(255,70,90) if a else (150,40,60)); f.r(22,26,22,26,(60,150,255) if not a else (30,70,140))
    f.e(5,24+a,9,28+a,BR); f.e(22,25-a,26,29-a,BR); return f
def cool(t):
    f=F((255,205,70)); 
    for k in range(6):
        a=k*math.pi/3+t*math.pi/36; f.p([(16,16),(16+30*math.cos(a),16+30*math.sin(a)),(16+30*math.cos(a+.5),16+30*math.sin(a+.5))],(255,180,50),(255,180,50))
    body(f,W); head(f,W); eyes(f); mouth(f)
    y=[-9,-6,-3,0,0,0,0,0,0,0,0,-4][t]+11
    f.r(6,y,25,y,INK); f.r(8,y,14,y+4,INK); f.r(17,y,23,y+4,INK)
    if y>=11:
        g=(t-3)%6; f.dot(9+g,y+1,(255,255,255)); f.dot(18+g if g<6 else 18,y+1,(255,255,255))
    f.r(12,22,19,22,(255,120,40)); return f
def ninja(t):
    f=F((190,45,60)); f.e(5,3,27,25,(235,90,80),(235,90,80)); hit=t%6 in(3,4); s=1 if t<6 else -1
    body(f,(45,48,66)); f.r(9,25,22,26,(230,60,60)); x=s if hit else 0
    head(f,(45,48,66),x,0,inner=(80,84,110)); f.r(8+x,11,23+x,15,O); eyes(f,x,0); f.l([(7+x,9),(24+x,9)],(230,60,60),2)
    w=int(round(wave(t%6,6))); f.l([(5+x,9),(1,7+w)],(230,60,60),2)
    X=(27 if hit else 21) if s>0 else (0 if hit else 6); f.l([(16,24),(X+2,21)],(45,48,66),3); f.e(X,18,X+4,23,O)
    if hit:
        for a,b in((0,-4),(0,7),(-2 if s>0 else 5,-3)): f.dot(X+2+a,20+b,(255,255,120)); f.dot(X+3+a,20+b,(255,255,120))
    return f
def space(t):
    f=F((16,18,44)); 
    for k in range(12):
        x=(k*17-t*(1+k%2)*8//3)%G; f.dot(x,(k*7+2)%G,(255,255,255) if k%2 else (140,170,255))
    d=int(round(1.4*wave(t))); f.e(1,24,8,31,(230,130,90),(180,90,70)); 
    f.e(9,20+d,22,33+d,(225,230,240)); f.r(13,25+d,18,27+d,(80,150,255)); head(f,GR,0,d,muzzle=W); eyes(f,0,d,blink(t)); mouth(f,0,d)
    f.d.ellipse((3,2+d,28,25+d),outline=(200,230,255)); f.d.arc((6,5+d,24,22+d),190,240,fill=(255,255,255)); return f
def party(t):
    h=[(255,120,160),(255,190,90),(130,220,140),(110,180,255)][t//3]; f=F(h); d=-(t%3==1)
    for k in range(14): f.dot((k*11+3)%G,(k*7+t*(8//3)+k*k)%G,[(255,255,255),(255,240,80),(120,80,255)][k%3])
    body(f,O,d,W); head(f,O,0,d+2,muzzle=W); eyes(f,0,d+2,'happy'); mouth(f,0,d+2,True)
    f.p([(11,10+d),(20,10+d),(15,0+d)],(120,80,255)); f.l([(13,7+d),(18,7+d)],(255,240,80)); f.e(14,-1+d,17,2+d,(255,255,255),(255,255,255))
    u=t%3; f.e(3,20-u,7,24-u,O); f.e(24,20-u,28,24-u,O); return f
def shiba(t):
    f=F((150,215,150)); c=(226,150,80); w=int(round(2*wave(t%4,4))); f.e(22+w,19,28+w,25,c); body(f,c,0,W); head(f,c,muzzle=W)
    f.dot(11,10,W); f.dot(20,10,W); f.e(7,15,11,20,W,W); f.e(20,15,24,20,W,W); f.e(11,14,20,21,W,W); eyes(f,0,0,blink(t)); f.r(14,15,17,16,INK); f.l([(15,17),(13,18)]); f.l([(16,17),(18,18)])
    if t%6<4: f.r(15,18,16,20+(t%2),(240,110,130))
    return f
def frog(t):
    f=F((120,190,240)); g=(95,190,90); b=t in(4,5,6); f.r(0,27,31,31,(60,140,190)); f.e(3,25,28,33,(50,150,80)); body(f,g,1,(220,240,170))
    f.e(7,4,14,12,g); f.e(17,4,24,12,g); f.e(5,8,26,22,g)
    for x in(10,20):
        if t==10: f.l([(x-1,8),(x+2,8)])
        else: f.r(x-1,6,x+2,10,W); f.r(x+(t//4==1),7,x+1+(t//4==1),9,INK)
    f.l([(9,16),(12,18),(19,18),(22,16)]); f.dot(8,14,(255,150,150)); f.dot(23,14,(255,150,150))
    if b: f.e(11,18,20,25,(235,245,190))
    return f
def capy(t):
    f=F((250,200,150)); c=(156,108,72); f.e(-4,24,36,40,(110,190,215),(80,160,190)); s=int(round(wave(t)))
    f.e(6,12,27,34,c); f.e(7,5,11,9,c); f.e(20,5,24,9,c); f.d.rounded_rectangle((6,7,25,23),6,fill=c,outline=INK); f.d.rounded_rectangle((9,14,22,22),3,fill=shade(c,.82))
    f.r(12,15,13,16,INK); f.r(18,15,19,16,INK); f.l([(13,19),(18,19)]); eyes(f,0,-2,'shut' if t%12>7 else 'open')
    f.e(12+s,1,19+s,8,(255,160,40)); f.dot(16+s,1,(70,150,60)); f.dot(17+s,0,(70,150,60)); f.r(0,27,31,31,(110,190,215))
    for k in range(3): f.l([((k*12+t)%G,28+k%2),((k*12+t)%G+4,28+k%2)],(190,230,240))
    return f
ALL=[orange,night,music,sleepy,gamer,cool,ninja,space,party,shiba,frog,capy]
sheet=Image.new('RGB',(N*G*Z,len(ALL)*G*Z))
for r,fn in enumerate(ALL):
    for t in range(N): sheet.paste(fn(t).i.resize((G*Z,G*Z),0),(t*G*Z,r*G*Z))
sheet.quantize(256,dither=0).save(sys.argv[1],optimize=True)
v=Image.new('RGB',(6*200,4*200))
for r,fn in enumerate(ALL):
    for j,t in enumerate((1,6)): v.paste(fn(t).i.resize((192,192),0),((r%6)*200,(r//6)*200*2+j*200))
v.save(sys.argv[2])
