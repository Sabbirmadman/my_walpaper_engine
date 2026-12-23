bands=cs(a*6+.19*cloud+.15*sn(52*v))
streak=sn(720*v+2*sn(a)+cloud)
c=mix([210,148,72],[71,32,16],sat((bands+.16*cloud-.2)*5+.18*cloud))
shell=mat('Chestnut',c*(1+.15*streak+.18*cloud)[...,None],.32,.17*streak+.15*bands)
cells=np.minimum(abs(sn(39*a+cloud)),abs(cs(150*v+sn(39*a)+cloud)))
skin=mat('Mantle',mix([104,82,52],[192,164,112],sat(sn(a)+.36*cells+.25*cloud)),.36,.58*cells)
black=eye()
bone('neck',(0,-.17,.09));bone('coil',(0,.104,.124))
for i in range(6):bone(str(i),(0,-.36+.17*i,0))
def foot(p,x,y):
 i=max(0,min(4.999,(p.y+.36)/.17))
 return blend(str(int(i)),str(int(i)+1),i%1)
tube(skin,foot,[(0,y,h,r,h) for y,r,h in [(-.384,.018,.019),(-.365,.065,.039),(-.31,.092,.048),(-.22,.097,.058),(-.12,.123,.081),(0,.143,.09),(.12,.138,.084),(.23,.121,.064),(.34,.095,.054),(.42,.065,.04),(.48,.032,.021),(.525,.005,.007)]],24,(1,0,0))
tube(skin,lambda p,x,y:blend('neck','body',y*1.42-.4),[(0,-.405,.146,.018),(0,-.386,.151,.065),(0,-.34,.151,.086),(0,-.286,.132,.078),(0,-.217,.111,.077),(0,-.098,.107,.117),(0,.072,.142,.137),(0,.17,.135,.093),(0,.235,.096,.047)],20)
path=[]
for t in np.linspace(-18,0,144):
 r=.204*exp(.148*t);ang=t-2.21
 path.append((.195-.87*r,.09+r*cos(ang),.295+r*sin(ang),r*.91,r*.64))
tube(shell,'coil',path,24)
for s in [-1,1]:
 bn=bone('feel'+str(s),(s*.044,-.36,.187),'neck')
 tube(skin,bn,[(s*.037,-.349,.18,.026),(s*.073,-.392,.233,.016),(s*.105,-.423,.288,.01),(s*.128,-.458,.344,.012)],10)
 oval(skin,bn,(s*.128,-.458,.344),(.018,.018,.021),10,6)
 oval(black,bn,(s*.134,-.466,.354),(.011,.011,.011),10,6)
 tube(skin,'neck',[(s*.041,-.365,.127,.019),(s*.077,-.409,.118,.012),(s*.111,-.446,.106,.005)],10)
def glide(k):
 def move(p,t):
  p('coil',x=.025*k*sin(t),loc=(0,.009*k*sin(t),.003*sin(t)))
  p('neck',x=.09*sin(t),z=.13*cos(t))
  for s in [-1,1]:p('feel'+str(s),x=.16*cos(t+s),y=.11*sin(2*t+s))
  for i in range(6):p(str(i),loc=(0,k*.014*sin(t+i*1.6),k*.005*(1+cos(t+i*1.6))))
 return move
finish('snail','Banded garden snail',.3,[('crawl',56,glide(1)),('idle',105,glide(.08))],(3,-1.54,1.04),(0,.007,.222),1.27)
