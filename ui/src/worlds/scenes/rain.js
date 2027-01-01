const SC = {};
// 過雨: a country bus shelter by a wet road, seen from low down. The picture is the lit panel of the shelter.
// One storm crosses the plain from left to right in the length of the song. The road is wet as far as the rain has come: that edge is the place in the song.
(()=>{
const cl=(x,a=0,b=1)=>Math.max(a,Math.min(b,x)),front=(L,X)=>(-L.asp-30+(2*L.asp+60)*X)
SC.rain={most:1.9e6,beat:[2.2,.3],poster:.5,
plot(w,h,{r=1,long=false,top=0,low=0}={}){const sq=r<1.4;let L
  if(w<760||h>w*1.15){const k=cl(w/400,.85,1.8),pad=Math.max(16,w*.045),sw=Math.min(w-pad*2-16,(h-505*k-top-low)*(sq?1:16/9),620),sh=sw/r,y=Math.max(top+84,h*(long?.075:sq?.125:.20));L={tall:true,k:k*.86,x:(w-sw)/2,y,w:sw,h:sh};L.hz=y+sh+34*k;L.line={left:pad+'px',right:pad+'px',top:L.hz+100*k+'px',textAlign:'center',fontSize:20*k+'px'};L.title={left:pad+'px',right:pad+'px',bottom:146*k+'px',fontSize:(long?18:28)*k+'px'}}
  else{const k=cl(Math.min(w/1376,h/820),.62,2.2),sh=Math.min((sq?344:282)*k,h*.44),sw=sh*r,x=w*(sq?.62:.60)-sw/2,y=h*.655-sh;L={tall:false,k,x,y,w:sw,h:sh,hz:h*.70};const lw=Math.min(w*.26,w-x-sw/2-24);L.line={left:x+sw/2-lw+'px',width:2*lw+'px',top:L.hz+97*k+'px',textAlign:'center',fontSize:25*k+'px'};L.title={left:48*k+'px',bottom:64*k+'px',width:w*.5-190*k+'px',fontSize:(long?20:38)*k+'px'}}
  L.asp=w/2/L.k;L.mid=w/2;return L},
tag(L,X){const x=L.mid+front(L,X)*L.k,left=x>L.mid*2-70*L.k;return{x:left?Math.min(x-12*L.k,L.mid*2-16):Math.max(x+12*L.k,16),y:L.hz+70*L.k,left}},
at(L,x){return cl(((x-L.mid)/L.k+L.asp+30)/(2*L.asp+60))},
ink(L,X,x,y,light){return !!light&&y>L.hz+6*L.k&&y<L.hz+88*L.k}, // the dry field in daylight
uni(gl,u,L,X){gl.uniform1f(u('k'),L.k);gl.uniform1f(u('hz'),L.hz);gl.uniform1f(u('fr'),front(L,X));gl.uniform1f(u('tall'),L.tall?1:0)}
}
const LIB=`uniform float k,hz,fr,tall,V;
float seg(vec2 p,vec2 a,vec2 b,float r){vec2 d=b-a;return length(p-a-d*clamp(dot(p-a,d)/dot(d,d),0.,1.))-r;}
float box(vec2 p,vec2 b,float r){vec2 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
const vec4 TW=vec4(-1.7,-.12,3.4,1.5);
`
// bk is not the window but the storm itself, in its own space TW: r = depth into the cloud, g = lit from the left, b = lit from the right, a = streaks of falling rain
SC.rain.bake=LIB+`float bil(vec2 p){float a=.5,s=0.;for(int i=0;i<6;i++){float n=vn(p)*2.-1.;s+=a*(1.-abs(n));p=mat2(1.6,1.2,-1.2,1.6)*p+3.7;a*=.50;}return s;}
float tower(vec2 q){float y=q.y,w=mix(.60,.43,smoothstep(0.,.50,y))+.70*smoothstep(.70,1.02,y)*smoothstep(1.26,1.02,y)+.05*sin(y*8.+1.)*smoothstep(.75,.4,y);float x=q.x+.12*y*y-.03*sin(y*5.);float e=min((w-abs(x))*1.05,(1.12+.04*sin(q.x*4.)-y)*1.7),an=smoothstep(.78,1.02,y);float b=bil(q*vec2(3.,3.3)+vec2(5.,2.)),wi=fbm(vec2(q.x*1.7,q.y*8.)+3.);return min(e,.40)+(mix(b,wi*.8+.18,an)-.62)*mix(.52,.34,an);}
void main(){vec2 q=TW.xy+gl_FragCoord.xy/(R*S)*TW.zw;float t=tower(q);vec2 g=vec2(0);for(int i=0;i<2;i++){float sx=i==0?-.75:.95;vec2 l=normalize(vec2(sx,.62));float a=clamp(.5+(t-tower(q+l*.085))*1.5,0.,1.),b=clamp(.5+(t-tower(q+l*.024))*3.6,0.,1.);float s=smoothstep(.12,.88,a*.68+b*.32);if(i==0)g.x=s;else g.y=s;}
 float x=q.x+.16*(q.y),st=.55*fbm(vec2(x*9.,q.y*1.3))+.45*fbm(vec2(x*31.,q.y*2.6+4.));o=vec4(clamp(t*.8+.5,0.,1.),g,st);}`
SC.rain.main=LIB+`
vec4 storm(vec2 q){vec2 u=(q-TW.xy)/TW.zw;return texture(bk,clamp(u,.002,.998));}
// a bicycle, side on, wheels at 0 and 1.06 m, unit = 1 m. returns distance
float bike(vec2 p){vec2 A=vec2(0.,.33),B=vec2(1.06,.33),bb=vec2(.44,.28),st=vec2(.33,.78),hd=vec2(.86,.80),hl=vec2(.90,.66);float d=1e9;for(int i=0;i<2;i++){vec2 c=p-(i==0?A:B);float r=length(c);if(r<.40){d=min(d,abs(r-.318)-.0135);d=min(d,r-.026);float a=atan(c.y,c.x)+.1,s=.3927;a=mod(a,s)-s*.5;d=min(d,max(abs(r*sin(a))-.0016,r-.31));float g=max(abs(r-.352)-.006,-(c.y+(i==0?-.06*c.x*0.-.03:.02)));d=min(d,g);}}
 d=min(d,seg(p,A,bb,.0095));d=min(d,seg(p,A,st+vec2(.02,-.06),.008));d=min(d,seg(p,bb,st+vec2(-.012,.05),.014));d=min(d,seg(p,bb,hl,.016));d=min(d,seg(p,mix(bb,st,.62),hd+vec2(.01,-.05),.0145));d=min(d,seg(p,hd,hl,.016));d=min(d,seg(p,hl,vec2(.975,.50),.012));d=min(d,seg(p,vec2(.975,.50),B,.010));
 d=min(d,seg(p,hd,vec2(.835,.93),.011));d=min(d,seg(p,vec2(.835,.93),vec2(.70,.965),.011));d=min(d,seg(p,vec2(.71,.965),vec2(.63,.945),.016));d=min(d,seg(p,vec2(.21,.875),vec2(.44,.865),.022));d=min(d,seg(p,vec2(.19,.88),vec2(.27,.872),.033));
 d=min(d,abs(length(p-bb)-.085)-.007);d=min(d,seg(p,bb,bb+vec2(.10,-.13),.008));d=min(d,seg(p,bb+vec2(.06,-.13),bb+vec2(.15,-.135),.010));d=min(d,seg(p,A+vec2(-.20,.385),vec2(.30,.70),.008));d=min(d,seg(p,A+vec2(-.06,.38),A,.006));d=min(d,seg(p,vec2(.05,.30),vec2(-.10,.0),.009));
 vec2 k_=p-vec2(1.05,.79);float bs=max(abs(k_.x)-.135-.16*k_.y,abs(k_.y)-.105);float wv=min(abs(fract(k_.x*32.)-.5),abs(fract(k_.y*32.)-.5))/32.;d=min(d,max(bs,min(wv-.0035,-bs-.012>0.?1.:abs(bs+.004)-.008)));return d;}
void main(){vec2 p=P;vec2 q=(p-vec2(R.x*.5,hz))/k;q.y=-q.y;float asp=R.x*.5/k,px=1./(k*S);
 float u=X*2.-1.,au=abs(u),K=smoothstep(.66,.20,au),day=L,late=smoothstep(.35,.98,X);
 // light of the hour: light mode is a summer afternoon that ends gold, dark mode the evening that ends in night
 vec3 sun=mix(mix(vec3(.78,.47,.40),vec3(.10,.13,.24),late),mix(vec3(2.5,2.25,1.9),vec3(3.0,1.5,.66),late),day);
 vec3 amb=mix(mix(vec3(.13,.17,.32),vec3(.035,.05,.105),late),mix(vec3(.42,.56,.82),vec3(.44,.41,.52),late),day);amb=mix(amb,mix(vec3(.020,.028,.040),vec3(.085,.115,.14),day),K);sun*=1.-.985*K;
 float v=clamp(q.y/600.,0.,1.);vec3 zen=mix(mix(vec3(.020,.040,.125),vec3(.006,.011,.030),late),mix(vec3(.075,.20,.47),vec3(.09,.14,.33),late),day),hor=mix(mix(vec3(.42,.27,.25),vec3(.075,.085,.15),late),mix(vec3(.58,.71,.82),vec3(1.05,.66,.38),late),day);
 vec3 sky=mix(hor,zen,pow(v,mix(.42,.52,day)));vec3 sK=mix(mix(vec3(.040,.056,.072),vec3(.008,.012,.019),pow(v,.5)),mix(vec3(.16,.205,.23),vec3(.030,.044,.058),pow(v,.55)),day);sky=mix(sky,sK,K);
 // the storm: far, over the shelter, far
 float cx=mix(-.66,.80,X)*asp,sz=mix(400.,1500.,pow(1.-au,1.7));vec2 tq=(q-vec2(cx,30.))/sz;vec4 s=storm(tq);float t=(s.r-.5)/.8;
 float tm=smoothstep(0.,mix(.045,.16,K)+.02*smoothstep(.75,1.,tq.y),t)*smoothstep(-.03,.16,tq.y+.05*(s.a-.5));float lit=mix(s.b,s.g,smoothstep(.35,.65,X))*mix(.35,1.,smoothstep(0.,.42,tq.y));
 vec3 cs=mix(mix(vec3(.045,.055,.105),vec3(.016,.021,.042),late),mix(vec3(.19,.245,.33),vec3(.22,.185,.27),late),day),cb=mix(mix(vec3(.80,.50,.44),vec3(.115,.13,.21),late),mix(vec3(1.10,1.05,.97),vec3(1.6,.84,.43),late),day);
 vec3 c=mix(cs,cb,lit);c=mix(c,mix(sK*.75,sK*1.7,lit),smoothstep(.5,.95,K));c=mix(c,sky,.42*(1.-K)*smoothstep(.45,0.,tq.y));vec3 col=mix(sky,c,tm*mix(1.,.62,smoothstep(.85,1.1,tq.y)));
 // sheet lightning inside the cloud, rare, only while it plays
 {float n=floor(T*.45),h=h1(vec2(n,7.)),ph=fract(T*.45);float fl=step(.72,h)*exp(-ph*9.)*(.6+.4*sin(ph*60.));vec2 o_=vec2((h1(vec2(n,3.))-.5)*.7,.25+.5*h1(vec2(n,5.)));col+=vec3(.42,.50,.80)*fl*mix(1.,.35,day)*exp(-dot(tq-o_,tq-o_)*7.)*tm*(.4+.8*s.a);}
 // ceiling of cloud while it stands over us, and the lit gap under its edge
 if(K>0.&&q.y>0.){float e=max(q.y,5.);vec2 w=vec2(q.x,620.)/e,mv=vec2(-X*8.,X*2.);float d=fbm(w*vec2(.36,.50)+mv+3.),d2=vn(w*vec2(1.1,1.5)+mv*2.6)*.6+.4*vn(w*vec2(2.6,3.4)+mv*4.);float dk=smoothstep(.34,.66,d+.14*d2-.02);vec3 dc=mix(sK*.55,sK*1.9,smoothstep(.25,.78,d2*.45+(1.-d)*.62));float gx=(q.x-fr*1.0)/(asp*.75);vec3 gap=mix(vec3(.16,.13,.12),vec3(.50,.53,.47),day)*(.35+.65*exp(-gx*gx));dc=mix(dc,gap,exp(-q.y/34.)*.85);col=mix(col,dc,K*mix(.80,1.,dk)*smoothstep(0.,10.,q.y));}
 // rain seen from far: a slanted grey veil that hangs from the cloud
 {float xs=tq.x+.16*tq.y,a=smoothstep(.50,.06,abs(xs+.04*sin(tq.y*9.)))*smoothstep(.24,.02,tq.y)*(.30+1.0*smoothstep(.25,.72,s.a));vec3 rc=mix(mix(hor*.40,vec3(.028,.036,.055),late),mix(vec3(.27,.33,.39),vec3(.42,.30,.29),late),day);col=mix(col,mix(rc,sK*1.05,K),clamp(a,0.,.90)*(1.-.55*K)*step(0.,q.y));}
 if(q.y<0.){float z=620./max(-q.y,.35),x=q.x*z/620.;float cz=mix(110.,8.,pow(1.-au,.7)),sx=cx*cz/620.;float shd=smoothstep(1.4,.5,length(vec2(x-sx,z-cz)/vec2(.55*sz*cz/620.,cz*1.05+5.)));float li=(1.-shd)*(1.-K);
  float gone=smoothstep(26.,-26.,q.x-fr+(vn(vec2(q.y*.09,3.))-.5)*50.);              // where the rain has been
  float fp=fbm(vec2(x*.10,z*.075)),band=vn(vec2(z*.085+.25*sin(x*.012),x*.006));vec3 al=mix(mix(vec3(.25,.20,.085),vec3(.40,.31,.135),fp),mix(vec3(.075,.115,.040),vec3(.13,.175,.065),fp),smoothstep(.48,.58,band)*smoothstep(8.,24.,z));
  float ad=clamp(z*.03,0.,1.),ear=mix(vn(vec2(x*40.,z*5.))*.6+.4*vn(vec2(x*15.,z*2.4)),.5,ad);al*=(.55+.7*ear)*(.82+.40*vn(vec2(x*.30-T*.45,z*.24)));vec3 g=al*(sun*li*mix(.42,.60,late)+amb*.75);
  // asphalt: old, patched, a worn middle line
  float rw=smoothstep(7.0,6.7,z+.35*(vn(vec2(x*5.,1.))-.5));float as_=vn(vec2(x*62.,z*34.))*.5+vn(vec2(x*23.,z*13.))*.5,pt=smoothstep(.02,.0,box(vec2(x-1.2,z-4.6),vec2(1.15,.55),.05));vec3 a2=vec3(.115,.113,.11)*(.66+.62*as_)*(.80+.40*fbm(vec2(x*.8,z*1.7)))*mix(1.,.72,pt);vec3 rc=a2*mix(1.,.36,gone)*(sun*li*.62+amb*.85);
  float mk=smoothstep(.075,.05,abs(z-4.05))*step(.46,fract(x*.20+.1))*smoothstep(.30,.55,as_+.18);rc=mix(rc,vec3(.52,.50,.43)*mix(1.,.5,gone)*(sun*li*.5+amb*.8),mk*.8);
  // water: lies where the asphalt is low, mirrors what stands above the horizon
  float low=fbm(vec2(x*.62+4.,z*1.35)),pu=smoothstep(.555,.60,low+.05*gone)*gone;float rn=K*smoothstep(240.,40.,abs(q.x-fr));
  vec2 rp=vec2(0.);if(K>.02){for(int i=0;i<2;i++){vec2 gq=vec2(x*(3.2+float(i)),z*(2.1+.6*float(i)))+float(i)*7.3,ii=floor(gq);float h=h1(ii),tt=fract(T*.9+h*5.);vec2 of=.3+.4*vec2(h1(ii+floor(T*.9+h*5.)),h1(ii+9.+floor(T*.9+h*5.)));vec2 f=(fract(gq)-of)*vec2(1.,1.);float rr=length(f);rp+=f/max(rr,.02)*sin((rr-tt*.45)*62.)*smoothstep(.09,.0,abs(rr-tt*.45))*(1.-tt)*step(rr,.5);}rp*=K;}
  float wob=(vn(vec2(x*9.+T*.7,z*17.-T))-.5)*(.8+3.*K)+rp.y*7.;float my=-q.y+wob*4.,mx=q.x+wob*3.+rp.x*6.;vec4 s2=storm((vec2(mx,my)-vec2(cx,30.))/sz);float t2=smoothstep(0.,.08,(s2.r-.5)/.8)*smoothstep(0.,.16,(my-30.)/sz);float mv=clamp(my/600.,0.,1.);vec3 ms=mix(mix(hor,zen,pow(mv,.5)),sK*1.5+exp(-my/60.)*mix(vec3(.05,.045,.04),vec3(.22,.24,.22),day),K);ms=mix(ms,mix(cs,cb,mix(s2.b,s2.g,smoothstep(.35,.65,X))),t2*(1.-K)*.9);
  // the panel in the wet road: colours only, drawn long, never a readable picture
  vec2 bc=vec2((scr.x+scr.z*.5-R.x*.5)/k,0.);float hw=scr.z/k*.5,bx=(q.x-bc.x+wob*7.)/hw;vec3 pc=covAt(vec2(clamp(bx*.5+.5,.06,.94),clamp(1.-(-q.y-60.)/260.,.1,.9)),mix(5.5,8.,V));pc*=min(1.,.26/max(dot(pc,vec3(.25,.65,.1)),.001));float sm=smoothstep(1.12,.80,abs(bx))*exp(-max(-q.y-80.,0.)/120.);
  float fres=mix(.10,.72,pu)*gone*mix(.30,1.,smoothstep(-205.,-84.,q.y));rc=mix(rc,ms,fres);rc+=pc*sm*mix(.05,mix(.22,.85,pu),gone)*mix(mix(.75,.22,day),1.,K)*(.75+.5*as_);g=mix(g,rc,rw);
  // grass verge at our feet
  float vg=smoothstep(2.72,2.62,z+.16*(vn(vec2(x*26.,2.))-.5)+.10*(vn(vec2(x*90.,5.))-.5));g=mix(g,vec3(.020,.028,.012)*(sun*li*.35+amb*.6),vg);
  g+=covAt(vec2(clamp(bx*.5+.5,.1,.9),.8),6.)*exp(-length(vec2(max(abs(q.x-bc.x)-hw,0.)/70.,(-q.y-72.)/38.)))*mix(mix(.10,.03,day),.16,K)*(1.-rw)*(.4+.9*ear);
  g=mix(g,mix(hor*.60,sK*1.05,K),pow(clamp(z/230.,0.,1.),2.)*.62);col=g;}
 {float tr=2.6+7.*pow(vn(vec2(q.x*.021,4.)),2.)+2.4*vn(vec2(q.x*.22,8.));tr*=smoothstep(.34,.58,vn(vec2(q.x*.0065,1.)));col=mix(col,mix(hor*.17+vec3(.004,.006,.006),sK*.20,K),clamp((tr-q.y)/px+.5,0.,1.)*step(-1.5,q.y)*.93);}
 vec3 blk=mix(vec3(.010,.011,.014),vec3(.022,.021,.021),day)*(1.-.5*K)+amb*.012;
 // telegraph line, from the left edge into the distance; one pole leans
 {float m=0.,vx=-asp*.10,x0=-asp*.985;for(int i=0;i<10;i++){float fi=float(i),z=1./(1.+fi*.80),z2=1./(1.+(fi+1.)*.80);vec2 b=vec2(vx+(x0-vx)*z,-62.*z),up=normalize(vec2(i==2?.045:.006*sin(fi*5.),1.));if(q.x>vx+30.)break;float H=372.*z;vec2 tp=b+up*H,cr=vec2(up.y,-up.x);float d=min(seg(q,b,tp,2.7*z+.25),min(seg(q,b+up*H*.93-cr*25.*z,b+up*H*.93+cr*25.*z,1.6*z+.2),seg(q,b+up*H*.85-cr*17.*z,b+up*H*.85+cr*17.*z,1.4*z+.2)));m=max(m,clamp(-d/px+.5,0.,1.)*mix(.30,1.,smoothstep(0.,.35,z)));
   if(i<9){vec2 b2=vec2(vx+(x0-vx)*z2,-62.*z2);for(int j=0;j<4;j++){float ox=j==0?-24.:j==1?24.:j==2?-16.:16.,hy=j<2?.945:.865;vec2 a=b+vec2(ox*z,372.*z*hy),e=b2+vec2(ox*z2,372.*z2*hy);if(q.x>=a.x&&q.x<=e.x){float tt=(q.x-a.x)/(e.x-a.x),yw=mix(a.y,e.y,tt)-tt*(1.-tt)*(64.+9.*float(j))*z,sp=(e.y-a.y)/(e.x-a.x);m=max(m,clamp(.5+(.5*mix(z,z2,tt)+.15-abs(q.y-yw)/sqrt(1.+sp*sp))/px,0.,1.)*.7*smoothstep(0.,.3,z));}}}}
  col=mix(col,blk,m);}
 // close rain, behind the shelter only: hardly strokes, a restless veil before the far land; thickest where the front stands
 if(K>.01){float a=K*smoothstep(1.15,.25,abs(q.x-fr)/asp),u1=(q.x+q.y*.10);float st=vn(vec2(u1*.42,q.y*.006+T*2.6))*vn(vec2(u1*.17+9.,q.y*.004+T*1.9))*2.;float dep=smoothstep(-70.,40.,q.y);col=mix(col,sK*1.25,a*dep*(.10+.20*st));}
 // somebody is coming: two lamps far down the road at the very end (portrait: the wall hides them, their light on the road is below)
 if(tall<.5){float b=smoothstep(.93,1.,X);vec2 l=vec2((scr.x-R.x*.5)/k-22.-128.,15.+9.*b);for(int i=0;i<2;i++){vec2 d=q-l-vec2(float(i)*(5.+9.*b),0.);float r=length(d);col+=b*vec3(1.,.86,.60)*(2.2*exp(-r*r/(2.+5.*b))+.35*exp(-r/8.)+.09*exp(-r/46.));}}
 // the shelter: cast concrete, a slab on two walls, the panel in the right part, a bench in the open part. 176 units = 1 m, our eye is 0.4 m above the road
 {vec2 bc=(scr.xy+scr.zw*.5-vec2(R.x*.5,hz))/k;bc.y=-bc.y;vec2 hs=scr.zw*.5/k;float gy=-72.,bay=tall>.5?0.:228.,xr=bc.x+hs.x+30.,xl=bc.x-hs.x-(tall>.5?30.:22.)-bay,top=bc.y+hs.y+34.;vec2 uv=clamp((P-scr.xy)/scr.zw,0.,1.);
  float pan=box(q-vec2(bc.x+4.,(gy+top)*.5),vec2(hs.x+26.,(top-gy)*.5),1.);              // wall that carries the panel
  float wl=bay>0.?box(q-vec2(xl+9.,(gy+top)*.5),vec2(9.,(top-gy)*.5),1.):1e3,slab=box(q-vec2((xl+xr)*.5,top+9.),vec2((xr-xl)*.5+26.,10.),1.);
  float sof=max(max(xl-6.-q.x,q.x-xr-6.),max(top-9.-q.y+0.,q.y-top));                         // underside of the slab
  float be=bay>0.?min(box(q-vec2(xl+bay*.5+16.,gy+79.),vec2(bay*.5-6.,5.),1.),min(box(q-vec2(xl+64.,gy+38.),vec2(7.,38.),1.),box(q-vec2(xl+bay-34.,gy+38.),vec2(7.,38.),1.))):1e3;
  float con=.80+.26*fbm(q*vec2(.02,.035))+.10*vn(q*.6),drip=smoothstep(.45,.8,fbm(vec2(q.x*.11,q.y*.008)+2.))*smoothstep(top-150.,top,q.y);vec3 cm=vec3(.33,.325,.305)*con*(1.-.42*drip)*mix(1.,.72,smoothstep(gy+46.,gy,q.y+6.*vn(vec2(q.x*.1,1.))));
  float under=smoothstep(top-70.,top,q.y);vec3 li=amb*mix(.62,.28,under)+sun*(1.-K)*.10*(1.-under);float ih=box(q-bc,hs+4.,1.);vec3 pl=max(covAt(uv,6.5),vec3(.010,.011,.013));vec3 glow=pl*(.55*exp(-max(ih,0.)/9.)+.10*exp(-max(ih,0.)/60.))*mix(.8,.35,day*(1.-K));
  col=mix(col,cm*li+cm*glow,clamp(-min(pan,wl)/px+.5,0.,1.));
  // inside of the panel's case: a steel edge and the gap the light comes from
  {float m=clamp(-box(q-bc,hs+vec2(9.),2.)/px+.5,0.,1.);vec3 st=vec3(.10,.105,.11)*(amb*.8+sun*(1.-K)*.10)+pl*.035;st=mix(st,mix(covAt(uv,4.5),pl,.4)*mix(.50,.22,day*(1.-K)),smoothstep(5.,2.,ih+4.));if(ih<-3.2)st=vec3(.003);col=mix(col,st,m);}
  col=mix(col,vec3(.26,.20,.13)*(.75+.4*vn(vec2(q.x*.03,q.y*.9)))*(amb*.7+sun*(1.-K)*.08+pl*.05*exp(-(bc.x-hs.x-q.x)/120.)),clamp(-be/px+.5,0.,1.));
  col=mix(col,cm*(amb*.18+pl*.13*exp(-max(abs(q.x-bc.x)-hs.x,0.)/80.)*mix(1.,.4,day*(1.-K))),clamp(-sof/px+.5,0.,1.));
  float se=q.y-(top+19.);vec3 sc=cm*1.05*(amb*.85+sun*(1.-K)*.34)*(.85+.3*smoothstep(-20.,0.,se));col=mix(col,sc,clamp(-slab/px+.5,0.,1.));
  // drops from the edge of the slab
  if(K>.01){float dx=q.x/7.5,i0=floor(dx),h=h1(vec2(i0,4.)),tt=fract(T*(.75+.3*h)+h*9.),yy=top-4.-tt*tt*(top-gy);float d=length((q-vec2((i0+.5+.6*(h-.5))*7.5,yy))*vec2(1.,.16+.4*(1.-tt)))-.85;col+=K*step(.62,h)*step(xl-20.,q.x)*step(q.x,xr+20.)*clamp(-d/px+.5,0.,1.)*(sK*.9+pl*.10)*step(0.,box(q-bc,hs+9.,1.));}
  // the bicycle against the end wall
  if(bay>0.){vec2 b=(q-vec2(xl-218.,gy-5.))/176.;b=mat2(.9986,-.052,.052,.9986)*b;if(b.x>-.5&&b.x<1.5&&b.y>-.1&&b.y<1.1){float d=bike(b)*176.;float gr=exp(-pow((b.y+.0)*13.,2.))*smoothstep(-.35,.0,b.x)*smoothstep(1.45,1.1,b.x);col*=1.-.45*gr;vec3 bc2=blk*1.2+amb*.03+sun*(1.-K)*.012;col=mix(col,bc2,clamp(-d/px+.5,0.,1.));}}
 }
 if(tall>.5)col+=(col+vec3(.012))*smoothstep(.93,1.,X)*vec3(9.,7.4,4.9)*exp(-max(asp-q.x,0.)/95.)*smoothstep(-70.,-78.,q.y)*smoothstep(-190.,-90.,q.y);
 col*=1.-.30*smoothstep(.55,1.15,length((p-R*.5)/max(R.x,R.y)));col*=mix(1.,.62,smoothstep(-120.,-240.,q.y));
 vec3 vv=out3(tone(col*mix(mix(1.25,.86,day),mix(1.5,1.2,day),K)));vv+=(h1(gl_FragCoord.xy)-.5)/190.;o=vec4(vv,1.);}`
})()
export default SC.rain
