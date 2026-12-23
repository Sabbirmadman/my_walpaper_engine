ink=mat('Velvet',[33,24,19],.57)
black=eye()
shell=mat('Abdomen',mix([27,23,19],[185,140,83],sat((cs(48*v)-.86)*6)),.44)
wings=[]
for fore in [0,1]:
 r=v+.007*cloud
 veins=u*(9+fore)+.15*sn(v*6+u*5)
 edge=.83-.22*fore*np.exp(-((u-.2)/.19)**2)+.023*cs(veins*tau)
 web=abs(sn(pi*veins))
 mask=sat((web-.105-.15*(1-r))*14)*sat((edge-r)*120)*sat((u-.041)*150)*sat((.963-u)*140)*sat((r-.08)*9)
 if fore:mask=np.maximum(mask,sat((.08-abs(u-.26+.15*r))*130)*sat((.48-r)*110)*sat((r-.1)*9))
 mask*=sat((abs(r-.46-.092*sn(5*u)-.018*cs(veins*tau))-.012)*150+sat((abs(u-.42)-.21)*60))
 c=mix([24,19,21],mix([184,53,6],[255,151,26],sat(r+.16*cloud+.11*web)),mask)
 dots=0
 for i in range(16):
  X=(i+.5)/16
  for Y,R in [(.951,.016),(.897,.022)]:
   dots=np.maximum(dots,sat((R*(1+.24*sin(i*12))-np.hypot((u-X)*1.44,r-Y))*270))
 if fore:
  for i in range(5):
   dots=np.maximum(dots,sat((1-((u-.095-.066*i)/.024)**2-((r-.74+.045*sin(.9*i))/.063)**2)*7))
 wings.append(mat('Paprika'+str(fore),mix(c,[255,236,192],dots),.54,.09*grain+.28*(1-mask)))
oval(shell,'body',(0,.074,0),(.018,.124,.02),16,16)
oval(ink,'body',(0,-.066,0),(.035,.068,.036))
oval(ink,'body',(0,-.137,0),(.029,.026,.025))
for s in [-1,1]:
 bn=bone('wing'+str(s),(s*.018,-.078,.014))
 for fore in [0,1]:
  def wing(x,y):
   y=.015+.985*y;angle=(-.51+1.02*x if fore else .344+1.067*x)
   R=np.interp(x,np.linspace(0,1,11),[.22,.402,.506,.502,.464,.433,.39,.358,.323,.286,.248] if fore else [.253,.29,.324,.35,.36,.354,.343,.326,.30,.266,.174])
   R=.984*R+.004*cos(x*tau*(9+fore))
   return (s*(.012+R*y*cos(angle)),-.086+R*y*sin(angle),.004+.014*fore+.102*R*y+.019*y*sin(pi*x)+.004*y*cos(17*x))
  grid(wings[fore],lambda p,x,y:blend('body',bn,18*y),64,10,wing,False,s==1)
 oval(black,'body',(s*.021,-.145,0),(.014,.018,.017))
 tube(ink,'body',[(s*.008,-.149,.013,.0026),(s*.04,-.224,.052,.0017),(s*.069,-.274,.065,.002),(s*.081,-.29,.062,.004),(s*.089,-.298,.059,.001)],8)
 for i in range(3):
  y=-.105+.038*i;d=.05*(i-1)
  tube(ink,'body',[(0,y,0,.005),(s*.046,y+d,-.018,.004),(s*.062,y+1.4*d,-.067,.003),(s*.092,y+2*d,-.084,.0016)],7)
def flap(k):
 def move(p,t):
  p('body',x=.05*cos(t),loc=(0,0,-.021*k*sin(t)))
  for s in [-1,1]:p('wing'+str(s),y=-s*((.21+.92*sin(t)) if k else (.62+.52*sin(t))))
 return move
finish('butterfly','Monarch butterfly',.4,[('fly',8,flap(1)),('rest',86,flap(0))],(.47,-1.2,3),(0,-.022,0),1.38,0,False)
