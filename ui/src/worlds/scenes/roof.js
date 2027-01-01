const SC = {};
// 天窗: straight down on a flat roof. The one flat rectangle that really faces up is the skylight.
// The house next door stands to the west: the edge of its shadow crosses this roof in the length of the song. What is spent lies in the shade; at the end the skylight is the lamp.
(()=>{
const cl=(x,a=0,b=1)=>Math.max(a,Math.min(b,x))
// the edge at height y (scene units from the middle of the picture) for progress X, in scene units
const edge=(L,X)=>L.e0+(L.e1-L.e0)*X
SC.roof={poster:.46,
plot(w,h,{r=1,long=false,top=0,low=0}={}){const sq=r<1.4;let L
  if(w<760||h>w*1.15){const k=cl(w/400,.85,1.8),pad=Math.max(16,w*.045),sw=Math.min((w-pad*2)*(sq?.80:1),(h-430*k-top-low)*(sq?1:16/9),620),sh=sw/r;L={tall:true,k:k*.82,x:(w-sw)/2,y:Math.max(top+64,h*(long?.082:.115)),w:sw,h:sh};L.line={left:pad+'px',right:pad+'px',top:L.y+sh+34*k+'px',textAlign:'center',fontSize:20*k+'px'};L.title={left:pad+'px',right:pad+'px',bottom:146*k+'px',fontSize:(long?18:28)*k+'px'}}
  else{const k=cl(Math.min(w/1376,h/820),.62,2.2),sh=Math.min((sq?356:300)*k,h*.46),sw=sh*r,x=w*.385-sw/2,y=h*.43-sh/2;L={tall:false,k,x,y,w:sw,h:sh};const lw=Math.min(w*.30,x+sw/2-24);L.line={left:x+sw/2-lw+'px',width:2*lw+'px',top:y+sh+36*k+'px',textAlign:'center',fontSize:26*k+'px'};L.title={left:48*k+'px',bottom:64*k+'px',width:w*.5-190*k+'px',fontSize:(long?20:38)*k+'px'}}
  L.w0=w;L.mx=L.x+L.w/2;L.my=L.y+L.h/2;L.e0=-L.mx/L.k+(L.tall?20:46);L.e1=(w-L.mx)/L.k-(L.tall?-60:20);L.ty=L.tall?(L.h/2+122*L.k/.82)/L.k:-(L.my-56-52*L.k)/L.k;return L},
/** The time stands in the shade, just behind the edge, on its own line of the roof. */
tag(L,X){const x=L.mx+(edge(L,X)+SC.roof.prof(L.ty)*(.55+.9*X)-SC.roof.slant*L.ty)*L.k,left=x-14*L.k>30+80*Math.max(L.tall?1:.8,Math.min(L.tall?1:1.7,L.k));return{x:left?Math.min(x-14*L.k,L.w0-16):Math.max(x+14*L.k,-5),y:L.my+L.ty*L.k,left}},
at(L,x,y){const u=(x-L.mx)/L.k,v=(y-L.my)/L.k;let X=.5;for(let i=0;i<6;i++)X=cl((u-SC.roof.prof(v)*(.55+.9*X)+SC.roof.slant*v-L.e0)/(L.e1-L.e0));return X},
slant:.30,
/** At night all letters are light, so there is no edge to follow. */
edgeAt(L,X,y,lit){return lit?SC.roof.cut(L,X,y):-1e5},
/** Screen x where light and shade meet at screen height y: text that lies across the edge takes both inks from it. */
cut(L,X,y){const v=(y-L.my)/L.k;return L.mx+(edge(L,X)+SC.roof.prof(v)*(.55+.9*X)-SC.roof.slant*v)*L.k},
// outline of the neighbour's roof as it falls here: parapet, stair house, water tank on legs, aerial. same numbers as in the shader
prof(y){return (y>-250&&y<-96?78:0)+(y>120&&y<300?-34:0)},
ink(L,X,x,y,lit){if(!lit)return false;const v=(y-L.my)/L.k,e=L.mx+(edge(L,X)+SC.roof.prof(v)*(.55+.9*X)-SC.roof.slant*v)*L.k;return x>e+6*L.k},
uni(gl,u,L,X){gl.uniform1f(u('k'),L.k);gl.uniform1f(u('ed'),edge(L,X));gl.uniform1f(u('tall'),L.tall?1:0);gl.uniform1f(u('pt'),(L.tall?52:56)/L.k)}
}
const LIB=`uniform float k,ed,tall,pt;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,s,-s,c);}
float box(vec2 p,vec2 b,float r){vec2 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
float hull(vec2 p,vec2 b,vec2 s){vec2 c=s*.5;float d=box(p-c,b+abs(c),2.);vec2 n=normalize(vec2(-s.y,s.x)+1e-5);return max(d,abs(dot(p,n))-dot(abs(n),b));}
float seg(vec2 p,vec2 a,vec2 b,float r){vec2 d=b-a;return length(p-a-d*clamp(dot(p-a,d)/dot(d,d),0.,1.))-r;}
vec2 W,W0,Hs,PAR,LOU,TNK,PIP;
void place(){vec2 m=scr.xy+scr.zw*.5;W=(R-m)/k;W0=-m/k;Hs=scr.zw*.5/k;if(tall>.5){PAR=vec2(W.x-52.,Hs.y+206.);LOU=vec2(W.x-122.,Hs.y+312.);TNK=vec2(W0.x+18.,W0.y+pt+30.);PIP=vec2(-96.,Hs.y+236.);}else{PAR=vec2(Hs.x+278.,16.);LOU=vec2(Hs.x+176.,166.);TNK=vec2(W0.x+104.,W0.y+pt+92.);PIP=vec2(W0.x+92.,60.);}}
float parasol(vec2 p){p=rot(.3)*(p-PAR);float a=atan(p.y,p.x),s=.78539816;a=mod(a,s)-s*.5;return length(p)*cos(a)-78.*(1.-.03*cos(a*8.));}
float sh(float d,float pen){return smoothstep(-pen,pen,d);}
`
// bk: rgb = albedo as sqrt, a = open sky 0..1. no light in it
SC.roof.bake=LIB+`void main(){place();vec2 p=(P-scr.xy-scr.zw*.5)/k;float px=1./(k*S);
 // washed concrete with exposed grit; slabs cast on the spot, so the joints are not a grid
 float v=fbm(p*.017),grit=vn(p*1.9)*.5+.5*vn(p*.83+7.);vec2 g=vec2(p.x+37.,p.y+61.)/vec2(232.,196.);g.x+=.37*mod(floor(g.y),2.);vec2 c=floor(g),f=abs(fract(g)-.5);float j=min((.5-f.x)*232.,(.5-f.y)*196.)+1.5*(vn(p*.12)-.5);
 float al=mix(.37,.45,v)*(.93+.12*h1(c+5.))*mix(.86,1.08,grit);vec3 a=al*vec3(1.05,1.,.93);
 // where water runs to the drain it is darker, along the joints and towards PIP, nowhere else
 vec2 dr=p-PIP;float run=exp(-abs(dr.y+dr.x*.05+6.*sin(dr.x*.02))/mix(9.,30.,smoothstep(0.,300.,abs(dr.x))))*smoothstep(330.,20.,abs(dr.x));a*=1.-.30*run*(.5+.8*fbm(p*vec2(.02,.09)));
 a*=mix(.55,1.,smoothstep(.4,2.2,j));a*=1.-.13*exp(-max(j,0.)/9.);
 float ao=1.;
 // drain: iron grid
 {vec2 q=p-PIP;float d=box(q,vec2(13.),2.);float m=clamp(-d/px+.5,0.,1.);a=mix(a,mix(vec3(.02),vec3(.17,.16,.15),smoothstep(.25,.35,abs(fract(q.x/5.2)-.5))),m);a*=1.-.3*exp(-max(d,0.)/4.)*(1.-m);}
 // an old repair with tar along one joint, and the ghost of something that stood here for years
 {float d=seg(p,vec2(Hs.x+96.,-Hs.y-30.),vec2(Hs.x+92.,-20.),5.+3.*vn(p*.09));a=mix(a,vec3(.055,.052,.05)*(.8+.5*grit),.85*smoothstep(1.,-1.,d));float o_=abs(length(p-vec2(W0.x+190.,W.y-265.))-31.);a*=1.-.16*exp(-o_*o_/9.);}
 ao*=1.-.55*exp(-max(box(p,Hs+13.,3.),0.)/9.);ao*=1.-.5*exp(-max(length(p-TNK)-58.,0.)/14.);ao*=1.-.4*exp(-max(p.y-W0.y-pt,0.)/16.);
 o=vec4(sqrt(a),ao);}`
SC.roof.main=LIB+`
// what is left of the sun at a place: the outline of the house next door, softer the farther it falls
float west(vec2 p,float h){float y=p.y,m=.55+.9*X,q=p.x-ed+.30*y-h*1.4;float pr=(step(-250.,y)*step(y,-96.)*78.-step(120.,y)*step(y,300.)*34.)*m;float pen=2.5+5.*X;float d=q-pr;
 // tank on four legs and an aerial with three bars, seen as shadow
 vec2 c=vec2(q-126.*m,y+176.);float t=min(box(c,vec2(17.*m,25.),7.),min(seg(c,vec2(-44.*m,-16.),vec2(-10.*m,-16.),1.6),seg(c,vec2(-44.*m,16.),vec2(-10.*m,16.),1.6)));
 vec2 n=vec2(q,y-214.);float an=min(seg(n,vec2(0.),vec2(104.*m,0.),.9),min(seg(n,vec2(98.*m,-21.),vec2(98.*m,21.),.8),min(seg(n,vec2(87.*m,-16.),vec2(87.*m,16.),.8),seg(n,vec2(76.*m,-24.),vec2(76.*m,24.),.8))));
 return sh(d,pen)*sh(t,pen*.9)*mix(1.,sh(an,pen*.45),.8);}
void main(){place();vec2 p=(P-scr.xy-scr.zw*.5)/k;float px=1./(k*S);
 // the sun: high afternoon at first, low and red at the end, always from the left
 float el=radians(mix(56.,14.,pow(X,.8))),len=min(1./tan(el),2.7);vec2 dir=normalize(vec2(1.,.16)),s=dir*len;float low=smoothstep(.25,1.,X),nt=smoothstep(.58,1.,X);
 vec3 sun=mix(vec3(3.0,2.66,2.2),vec3(3.1,1.42,.55),low)*mix(.92,.72,low);vec3 sky=mix(vec3(.30,.40,.56),vec3(.20,.25,.44),smoothstep(0.,.6,X));sky=mix(sky,vec3(.034,.046,.098),nt)*mix(.66,1.,nt)*(1.+.35*L*(1.-nt));
 // dark mode: a full moon takes the sun's way, and the skylight is the lamp from the start
 float D=1.-L;sun=mix(sun,vec3(.074,.098,.150)*mix(1.,1.5,X),D);sky=mix(sky,vec3(.019,.025,.050),D);nt=max(nt,D);
 float we=west(p,0.),pen=1.2+len*1.3;
 vec4 b=texture(bk,gl_FragCoord.xy/(R*S));vec3 alb=b.rgb*b.rgb;float ao=b.a,li=we;
 #define SHD(d,h) li*=sh(d,pen*(h)/34.+px*.6);
 SHD(hull(p,Hs+13.,s*24.),16.)
 SHD(parasol(p-s*104.),58.) SHD(seg(p,PAR,PAR+s*104.,1.7),22.)
 SHD(hull(rot(-.16)*(p-LOU),vec2(74.,24.),rot(-.16)*s*15.),12.)
 SHD(seg(p,TNK,TNK+s*96.,58.),46.)
 SHD(p.y-W0.y-pt-s.y*30.,20.)
 // washing on a line: three sheets seen from above are three thin strips, their shadows are the sheets
 vec2 la=vec2(Hs.x+96.,W0.y+pt+74.),lb=vec2(W.x+30.,W0.y+pt+34.),e=normalize(lb-la),n=vec2(-e.y,e.x);float cloth=1e9;
 if(p.y<la.y+320.){for(int i=0;i<4;i++){float fi=float(i),st=34.+fi*118.+20.*h1(vec2(fi,2.)),wd=52.+34.*h1(vec2(fi,3.)),sw=3.*sin(T*.8+fi*1.7);if(i==2)continue;vec2 a=la+e*st+e*wd*.5;vec2 q=p-a;float u=dot(q,e),bow=3.*sin(u*.07+T*.6+fi*2.)+2.*sin(u*.16-T*.9);
   float top=100.,bot=mix(34.,18.,h1(vec2(fi,9.)));vec2 qs=q-s*bot;float v=dot(qs,n)/max(dot(s,n),.05),uu=dot(qs-s*v,e);float d=max(abs(uu)-wd*.5-1.5*sin(v*.08+fi),max(-v,v-(top-bot))*max(dot(s,n),.05));li*=mix(1.,sh(d,pen*2.),.88);cloth=min(cloth,max(abs(u)-wd*.5,abs(dot(q,n)-bow)-2.1));}
  li*=1.-.55*(1.-sh(seg(p-s*100.,la,lb,.9),pen*1.6));}
 // the skylight as a lamp: its colours lie on the roof round it, most at the kerb
 vec2 uv=clamp((P-scr.xy)/scr.zw,0.,1.);float ds=max(box(p,Hs+13.,3.),0.);vec3 near=max(mix(covAt(uv,5.),covAt(uv,7.),smoothstep(0.,90.,ds)),vec3(.050,.041,.031)),lamp=near*(.95*exp(-ds/26.)+.42*exp(-ds/120.)+.05*exp(-ds/420.))*(.05+1.5*nt)*(.92+.16*E);
 vec3 L_=sun*sin(el)*1.25*li+sky*ao+lamp;vec3 col=alb*L_;
 // lounger with a towel somebody left, sandals beside it
 {vec2 q=rot(-.16)*(p-LOU);float d=box(q,vec2(74.,24.),4.),m=clamp(-d/px+.5,0.,1.);if(d<40.){float sl=smoothstep(.05,.13,abs(fract(q.x/7.)-.5));vec3 a=mix(vec3(.05,.035,.025),vec3(.36,.245,.15)*(.75+.5*vn(vec2(floor(q.x/7.)*7.,q.y*.06)))*(.9+.2*vn(q*.7)),sl);a*=mix(.75,1.,smoothstep(27.,29.,abs(q.x+32.)-0.));float pl=west(p,10.)*sh(parasol(p-s*90.),pen*2.5);vec3 lt=sun*sin(el)*1.25*pl+sky+lamp;col=mix(col,a*lt,m);
   vec2 t=rot(.10)*(q-vec2(12.,2.));t.y+=1.6*sin(t.x*.09)+.8*sin(t.x*.23);float td=box(t,vec2(38.,21.),2.),tm=clamp(-td/px+.5,0.,1.);float fold=.5+.5*sin(t.x*.31+1.2*sin(t.y*.12));vec3 tc=mix(vec3(.62,.60,.56),C2*.8+.06,step(abs(abs(t.x)-29.),3.2))*(.80+.26*fold);col*=1.-.35*(1.-tm)*m*exp(-max(td,0.)/3.);col=mix(col,tc*lt*(.9+.12*vn(t*1.4)),tm);}
  for(int i=0;i<2;i++){vec2 z=rot(i==0?.5:.92)*(p-LOU-vec2(-38.+float(i)*13.,44.+float(i)*5.));float d2=length(z*vec2(.46,1.))-4.4+.7*sin(z.x*.25);vec3 a=vec3(.14,.075,.045)*(.7+.3*step(1.4,abs(abs(z.y)-z.x*.35)));col*=1.-.35*exp(-max(d2,0.)/2.);col=mix(col,a*(sun*sin(el)*1.25*li+sky+lamp),clamp(-d2/px+.5,0.,1.));}}
 // water tank, steel
 {vec2 q=(p-TNK)/58.;float r=length(q),m=clamp((1.-r)*58./px+.5,0.,1.);if(m>0.){float an=atan(q.y,q.x);vec3 nn=normalize(vec3(q*.55*smoothstep(.1,1.,r),1.)),sd=normalize(vec3(-s,1.));float bz=pow(abs(cos(an-atan(dir.y,dir.x))),10.);vec3 a=vec3(.36,.37,.38)*(.85+.5*bz*smoothstep(.1,.5,r))*(.94+.08*vn(vec2(an*20.,r*2.)));float l2=west(p,60.);vec3 t=a*(sun*max(dot(nn,sd),0.)*l2+sky);t*=1.-.5*smoothstep(.93,.96,r)*step(r,.985);t*=1.-.5*exp(-pow((length(q-vec2(.22,.1))-.27)/.018,2.));col=mix(col,t,m);}}
 // parasol: eight panels of canvas, one lighter where it was mended
 {float d=parasol(p),m=clamp(-d/px+.5,0.,1.);if(m>0.){vec2 q=rot(.3)*(p-PAR);float a=atan(q.y,q.x),se=.78539816,i=floor(a/se),am=(i+.5)*se-.3,rr=length(q);vec3 nn=normalize(vec3(vec2(cos(am),sin(am))*.36,1.)),sd=normalize(vec3(-s,1.));vec3 a2=mix(C2,vec3(.42,.36,.27),.45)*(.92+.12*vn(q*.22))*(i==1.?1.18:1.);float fa=mod(a,se),rib=min(fa,se-fa)*rr;float l2=west(p,64.);vec3 t=a2*(sun*max(dot(nn,sd),0.)*l2*1.05+sky*1.05+near*.10*nt);t*=1.-.30*exp(-rib*rib/1.8);t*=1.+.10*sin(rr*.16+i*2.)*smoothstep(20.,70.,rr);t*=1.-.7*(1.-smoothstep(2.2,3.4,rr));col=mix(col,t,m);}}
 {float m=clamp(-cloth/px+.5,0.,1.);float l2=west(p,66.);col=mix(col,vec3(.70,.68,.64)*(sun*.55*l2+sky),m);col=mix(col,vec3(.05)*(sun*l2+sky),clamp(-seg(p,la,lb,.55)/px+.5,0.,1.)*.8*(1.-m));}
 // parapet
 {float d=p.y-W0.y-pt,m=clamp(-d/px+.5,0.,1.);vec3 a=vec3(.50,.475,.435)*(.90+.18*fbm(p*.08));col=mix(col,a*(sun*sin(el)*1.25*west(p,34.)+sky),m);}
 // kerb of the skylight: zinc, bevelled; the inner face is lit from the room below
 {float d=box(p,Hs+13.,2.),m=clamp(-d/px+.5,0.,1.);if(m>0.){vec2 a=abs(p)-Hs;vec3 nn=normalize(vec3(a.x>a.y?vec2(sign(p.x),0.):vec2(0.,sign(p.y)),1.2)),sd=normalize(vec3(-s,1.));vec3 z=vec3(.21,.22,.225)*(.86+.28*vn(p*vec2(.3,.9)))*(sun*max(dot(nn,sd),0.)*west(p,24.)+sky);z=mix(z,near*(.18+.75*nt)+vec3(.006),smoothstep(px,-px,box(p,Hs+4.5,1.)));if(max(a.x,a.y)<1.5)z=vec3(.004);z*=1.-.45*exp(-abs(a.x-a.y)/.8)*step(0.,min(a.x,a.y));col=mix(col,z,m);}}
 col*=1.-.22*smoothstep(.5,1.1,length((P-R*.5)/max(R.x,R.y)));col*=mix(.86,1.45,nt)*mix(1.,1.10,L);
 vec3 vv=out3(tone(col));vv+=(h1(gl_FragCoord.xy)-.5)/200.;o=vec4(vv,1.);}`
})()
export default SC.roof
