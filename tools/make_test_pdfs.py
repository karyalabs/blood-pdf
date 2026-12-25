import math, os, random, sys
from reportlab import rl_config
rl_config.useA85 = 0
from reportlab.pdfgen import canvas
from reportlab.lib.pagesizes import A4
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
W,H = A4
# 1. vector page: many filled/stroked shapes and curves
c = canvas.Canvas(f"{out}/vector.pdf", pagesize=A4, pageCompression=1)
random.seed(1)
for p in range(3):
    for i in range(400):
        c.setFillColorRGB(random.random(), random.random(), random.random())
        c.setStrokeColorRGB(random.random(), random.random(), random.random())
        c.setLineWidth(random.uniform(0.5,4))
        x,y = random.uniform(0,W), random.uniform(0,H)
        k = i % 4
        if k==0: c.rect(x,y,random.uniform(10,80),random.uniform(10,80), fill=1, stroke=1)
        elif k==1: c.circle(x,y,random.uniform(5,40), fill=1, stroke=0)
        elif k==2:
            pth = c.beginPath(); pth.moveTo(x,y)
            for j in range(4): pth.curveTo(*[random.uniform(0,W) if q%2==0 else random.uniform(0,H) for q in range(6)])
            c.drawPath(pth, fill=0, stroke=1)
        else:
            c.wedge(x-30,y-30,x+30,y+30, random.uniform(0,360), random.uniform(30,300), fill=1, stroke=1)
    c.showPage()
c.save()
# 2. text: 100 pages of standard-14 Helvetica text
c = canvas.Canvas(f"{out}/text100.pdf", pagesize=A4, pageCompression=1)
words = "the quick brown fox jumps over lazy dog general purpose media crate renders pages fast".split()
for p in range(100):
    c.setFont("Helvetica", 10)
    y = H-50
    while y > 40:
        c.drawString(40, y, " ".join(random.choice(words) for _ in range(14)) + f" p{p+1}")
        y -= 13
    c.showPage()
c.save()
# 3. mixed: vector diagram + Times text on one page
c = canvas.Canvas(f"{out}/mixed.pdf", pagesize=A4, pageCompression=1)
c.setFont("Times-Roman", 24); c.drawString(60, H-80, "Quarterly chart")
for i in range(12):
    h = 50+200*abs(math.sin(i))
    c.setFillColorRGB(0.2,0.4,0.8); c.rect(70+i*38, 120, 28, h, fill=1, stroke=0)
c.setStrokeColorRGB(0.8,0.1,0.1); c.setLineWidth(3)
pth = c.beginPath(); pth.moveTo(70,150)
for i in range(12): pth.lineTo(84+i*38, 160+180*abs(math.cos(i*0.6)))
c.drawPath(pth, stroke=1, fill=0)
c.showPage(); c.save()
