const SC = {};
// 穹: a round stone hall with one hole in the roof. Unit = radius of the hall, axis y. The eye looks straight ahead (shift lens), so verticals stay vertical.
// The sun ray is followed back to the hole: that one test shapes the disc on dome, wall, niche and floor.
(()=>{
const WT=1.22,N=96,cl=(x,a=0,b=1)=>Math.max(a,Math.min(b,x)),mx=(a,b,t)=>a+(b-a)*t
// where the middle of the disc goes, as points on the stone [x,y,z]; wall points have x²+z²=1, floor points y=0
const wall=(a,y)=>[Math.sin(a),y,Math.cos(a)],dome=(a,e)=>[Math.sin(a)*Math.cos(e),WT+Math.sin(e),Math.cos(a)*Math.cos(e)]
const WIDE=[dome(.86,.07),wall(.95,1.10),wall(1.0,.86),wall(1.01,.62),wall(.99,.36),wall(.93,.10),[.62,0,.54],[.48,0,.36]],TALL=[wall(.40,.02),[.30,0,.78],[.12,0,.62],[-.06,0,.50],[-.20,0,.42],[-.30,0,.36]]
const cat=(P,t)=>{const n=P.length-1,i=Math.min(n-1,t*n|0),f=t*n-i,g=j=>P[cl(j,0,n)],a=g(i-1),b=g(i),c=g(i+1),d=g(i+2);return[0,1,2].map(k=>.5*(2*b[k]+(c[k]-a[k])*f+(2*a[k]-5*b[k]+4*c[k]-d[k])*f*f+(3*b[k]-a[k]-3*c[k]+d[k])*f*f*f))}
const O=[0,WT+1,0]
function hit(d){ // from the middle of the hole along d (points down) to the shell
  let t=-O[1]/d[1],x=d[0]*t,z=d[2]*t;if(x*x+z*z<1)return[x,0,z];const r=Math.hypot(d[0],d[2]);t=1/r;if(O[1]+d[1]*t<=WT)return[d[0]*t,O[1]+d[1]*t,d[2]*t];t=-2*d[1];return[d[0]*t,O[1]+d[1]*t,d[2]*t]}
const toScreen=(L,p)=>{const z=p[2]-L.eye[2];return[L.cx+(p[0]-L.eye[0])/z*L.f,L.hz-(p[1]-L.eye[1])/z*L.f]}
/** Sun direction for progress X: equal song time is equal way on the screen. */
function path(L){const P=L.tall?TALL:WIDE,pts=[];let s=0,last;for(let i=0;i<=N;i++){const c=cat(P,i/N),v=[c[0]-O[0],c[1]-O[1],c[2]-O[2]],l=Math.hypot(...v),d=v.map(q=>q/l),h=hit(d),q=toScreen(L,h);if(last)s+=Math.hypot(q[0]-last[0],q[1]-last[1])*(h[1]<.02&&!L.tall?2.6:1);last=q;pts.push([s,d,q,h])}pts.all=s;return pts}
function on(L,X){const p=L.path,w=cl(X)*p.all;let i=1;while(i<N&&p[i][0]<w)i++;const a=p[i-1],b=p[i],t=(w-a[0])/Math.max(1e-6,b[0]-a[0]),d=a[1].map((v,k)=>mx(v,b[1][k],t)),l=Math.hypot(...d),n=d.map(v=>v/l),h=hit(n);return{d:n,c:h,q:toScreen(L,h)}}
SC.dome={
plot(w,h,{r=1,long=false,top=0,low=0}={}){const sq=r<1.4;let L
  if(w<760||h>w*1.15){const k=cl(w/400,.85,1.8),pad=Math.max(16,w*.045),sw=Math.min((w-pad*2)*(sq?.86:1),(h-440*k-top-low)*(sq?1:16/9),620),sh=sw/r,y=long?Math.max(top+92,h*.078):Math.max(top+92,h*.135-(sq?0:-h*.05)),x=(w-sw)/2,ks=k*.80,hz=Math.min(h-330*k,y+sh+(sq?10:60)*k);L={tall:true,x,y,w:sw,h:sh,k:ks,hz,f:800*ks,eye:[0,.20,-.87],man:[-.27,.40]};L.cx=x+sw/2;const fl=hz+.2/1.87*L.f;L.title={left:pad+'px',right:pad+'px',bottom:146*k+'px',textAlign:'left',fontSize:(long?18:28)*k+'px'};L.line={left:pad+'px',right:pad+'px',top:fl+104*ks+'px',textAlign:'center',fontSize:20*k+'px'}}
  else{const k=cl(Math.min(w/1376,h/820),.62,2.2),sh=Math.min((sq?322:262)*k,h*.42),sw=sh*r,x=w*.36-sw/2,y=h*.668-sh,hz=h*.655;L={tall:false,x,y,w:sw,h:sh,k,hz,f:800*k,eye:[-.40,.20,-.87],man:[.50,.42]};L.cx=x+sw/2-.40/1.82*L.f;const fl=hz+.2/1.82*L.f;L.title={left:48*k+'px',bottom:64*k+'px',width:w*.5-190*k+'px',textAlign:'left',fontSize:(long?20:38)*k+'px'};L.line={left:x+sw/2-Math.min(w*.30,x+sw/2-24)+'px',width:2*Math.min(w*.30,x+sw/2-24)+'px',top:Math.min(fl+20*k,h-206*k)+'px',textAlign:'center',fontSize:(26*k)+'px'}}
  L.path=path(L);return L},
/** The time stands beside the disc, on the side away from the picture. */
tag(L,X){const o=on(L,X),R=L.f*.17/(o.c[2]-L.eye[2]);if(L.tall){const left=o.q[0]+R*1.12+108>L.x*2+L.w;return{x:o.q[0]+(left?-1:1)*(R*1.12+10),y:o.q[1],left}}return {x:o.q[0]+R*(o.c[1]<.001?1.35:1.22)+14*L.k,y:o.q[1],left:false}},
/** Pointer to progress: the nearest place on the path, near the one held before. */
at(L,x,y,X){let b=1e9,v=X;for(let i=0;i<=200;i++){const u=i/200,q=on(L,u).q,d=Math.hypot(q[0]-x,q[1]-y)+Math.abs(u-X)*40*L.k;if(d<b){b=d;v=u}}return v},
poster:.52,
ink(L,X,x,y,light){return !!light},
uni(gl,u,L,X){const o=on(L,X),s=o.d;gl.uniform1f(u('k'),L.k);gl.uniform1f(u('hz'),L.hz);gl.uniform1f(u('cx'),L.cx);gl.uniform3f(u('eye'),...L.eye);gl.uniform2f(u('man'),...L.man);gl.uniform1f(u('uw'),L.w/2/L.f*1.82+.06);gl.uniform3f(u('S0'),-s[0],-s[1],-s[2]);gl.uniform3f(u('CC'),...o.c)}
}
const GEO=`uniform float k,hz,cx,uw,V;uniform vec3 eye,S0,CC;uniform vec2 man;
const float OC=.17,WT=1.22,NR=.155,NH=.54,BAY=.7853982;
float edge(float d,float w){return clamp(d/w+.5,0.,1.);}
// niches: a half round shaft with a round head in seven of the eight bays
float nd(vec3 p,out vec3 c){float an=atan(p.x,p.z),i=floor(an/BAY+.5),b=an-i*BAY;c=vec3(sin(i*BAY),NH,cos(i*BAY));return abs(i)<.5?-1.:NR-(p.y>NH?length(vec2(b,p.y-NH)):abs(b));}
// first stone along a ray from inside: 0 floor, 1 wall, 2 dome, 3 niche
float gN;int gF=0;
float shell(vec3 e,vec3 d,out int m){m=0;gN=-9.;float tf=d.y<0.?-e.y/d.y:1e9;vec3 q=e+d*min(tf,1e4);if(tf<1e8&&dot(q.xz,q.xz)<1.)return tf;
 float a=dot(d.xz,d.xz),b=dot(e.xz,d.xz),c=dot(e.xz,e.xz)-1.,t=(-b+sqrt(max(b*b-a*c,0.)))/a;q=e+d*t;
 if(q.y<=WT){m=1;vec3 n;gN=nd(q,n);if(gF==0?gN>0.:gF==2){m=3;vec2 o2=e.xz-n.xz;b=dot(o2,d.xz);c=dot(o2,o2)-NR*NR;float h=b*b-a*c;if(h>0.)t=(-b+sqrt(h))/a;if(e.y+d.y*t>NH){vec3 o3=e-n;b=dot(o3,d);c=dot(o3,o3)-NR*NR;t=-b+sqrt(max(b*b-c,0.));}if(t>tf){t=tf;m=0;}}return t;}
 vec3 s=e-vec3(0,WT,0);b=dot(s,d);c=dot(s,s)-1.;m=2;return -b+sqrt(b*b-c);}
vec3 gnorm(vec3 p,int m){if(m==0)return vec3(0,1,0);if(m==1)return vec3(-p.x,0,-p.z);if(m==2)return vec3(0,WT,0)-p;vec3 c;nd(p,c);return normalize(p.y>NH?c-p:vec3(c.x-p.x,0.,c.z-p.z));}
vec3 look(vec2 p){return normalize(vec3((p.x-cx)/(800.*k),(hz-p.y)/(800.*k),1.));}
// the fold of the octahedron is turned away from the eye, so it never shows as a seam
vec2 oenc(vec3 n){n.z=-n.z;n/=abs(n.x)+abs(n.y)+abs(n.z);vec2 s=vec2(n.x<0.?-1.:1.,n.y<0.?-1.:1.);return (n.z<0.?(1.-abs(n.yx))*s:n.xy)*.5+.5;}
vec3 odec(vec2 e){e=e*2.-1.;vec3 n=vec3(e,1.-abs(e.x)-abs(e.y));float t=max(-n.z,0.);n.xy-=vec2(n.x<0.?-t:t,n.y<0.?-t:t);n.z=-n.z;return normalize(n);}
`
// bk: rg = normal (octahedral), b = albedo as sqrt, a = open sky, 0.625 is 1
SC.dome.bake=GEO+`void main(){vec2 p=P;vec3 d=look(p);int m;float t=shell(eye,d,m);vec3 q=eye+d*t,n=gnorm(q,m);float px=t/(800.*k)/S*1.15/max(.22,abs(dot(d,n))),al=.5,ao=1.,far=smoothstep(.6,2.4,t);float an=atan(q.x,q.z);
 if(m==0){vec2 g=mat2(.7071,.7071,-.7071,.7071)*q.xz*5.2,c=floor(g+.5),f=abs(g-c);float v=fbm(g*1.3+c*7.);al=mix(.30,.40,v)*(.88+.22*h1(c+3.))*mix(mix(.62,.85,far),1.,edge(.5-max(f.x,f.y)-.006,px*5.2));ao=.45+.55*smoothstep(1.02,.84,length(q.xz));if(length(q.xz)>1.)ao*=.35;}
 else if(m==1||m==3){vec3 c;float b=an-floor(an/BAY+.5)*BAY,bay=floor(an/BAY+.5),y=q.y,v=fbm(vec2(an*9.,y*11.)),st=fbm(vec2(an*30.,y*2.5));al=mix(.37,.55,v)*(.86+.28*st);
  vec2 g=vec2(an*11.,y*16.);g.x+=.5*mod(floor(g.y),2.);vec2 gf=abs(fract(g)-.5);float jt=mix(.80,.92,far);al*=mix(jt,1.,edge(.5-gf.y-.02,px*16.))*mix(jt+.04,1.,edge(.5-gf.x-.012,px*11.))*(.92+.16*h1(floor(g)));
  if(m==3){float dp=length(q.xz)-1.;ao*=mix(.62,.20,smoothstep(0.,.13,dp))*mix(1.,.65,smoothstep(.2,.7,y));al*=.92;}
  else{float z=nd(q,c),rim=abs(z+.013);ao*=1.+.25*exp(-rim*rim/(.00002+px*px*.5))*step(.5,abs(bay));
   float cb=abs(abs(b)-.335),cw=.026,ok=step(uw,abs(an)),ic=edge(cw-cb,px)*step(y,.905)*step(.05,y)*ok,u=clamp((abs(b)-.335)/cw,-1.,1.)*sign(b);n=normalize(mix(n,normalize(n*sqrt(1.01-u*u)+vec3(q.z,0,-q.x)*u),ic));al=mix(al*mix(1.,.66,exp(-max(cb-cw,0.)*55.)*step(y,.92)*ok),mix(.42,.60,fbm(vec2(b*60.,y*9.))),ic);al=mix(al,.52,edge(.036-cb,px)*edge(.022-abs(y-.915),px)*ok);
   for(int i=0;i<5;i++){float y0=i==0?.940:i==1?.958:i==2?1.050:i==3?1.078:1.200,e=y-y0;ao*=1.+.35*exp(-e*e/(.00001+px*px*.6));ao*=1.-.42*exp(-max(-e,0.)*70.)*step(e,0.);}}
  ao*=mix(.5,1.,smoothstep(0.,.12,y));}
 else{vec3 s=q-vec3(0,WT,0);float el=asin(clamp(s.y,-1.,1.));al=mix(.38,.54,fbm(vec2(an*8.,el*12.)))*(.84+.32*fbm(vec2(an*26.,el*3.)));float W=6.2831853/28.,uu=(fract(an/W)-.5)*W,row=(el-.03)/.235,ri=floor(row),ce=cos((ri+.5)*.235);vec2 h=vec2(uu*cos(el),(fract(row)-.5)*.235);
  if(ri<5.&&ri>=0.){vec2 hs=vec2(W*.5*ce*.80,min(W*.5*ce*.88,.100));vec3 tu=normalize(vec3(q.z,0.,-q.x)),tv=normalize(cross(tu,n));if(tv.y<0.)tv=-tv;al*=.92+.16*h1(vec2(ri,floor(an/W)));vec3 nb=normalize(n);
   for(int i=0;i<3;i++){float g=1.-float(i)*.24;vec2 qq=h+vec2(0.,.0055*float(i)),a=abs(qq)-hs*g;float e=-max(a.x,a.y),in1=edge(e,px),bev=in1*(1.-smoothstep(.007,.007+px,e));vec3 gd=a.x>a.y?tu*sign(qq.x):tv*sign(qq.y);n=normalize(mix(n,normalize(nb*.75-gd),bev*.8));ao*=mix(1.,.82,in1)*(1.-.18*exp(-max(e-.007,0.)*160.)*in1);}}
  ao*=mix(.6,1.,smoothstep(0.,.03,el));}
 o=vec4(oenc(normalize(n)),sqrt(clamp(al,0.,1.)),clamp(ao*.625,0.,1.));}`
SC.dome.main=GEO+`vec3 SC_,PC,PP,CN;
float hole(vec3 p,float soft){float t=(WT+1.-p.y)/S0.y,r=length(p.xz+S0.xz*t)/OC;return (1.-smoothstep(1.-soft,1.+soft,r))*(1.06-.16*r*r);}
float seen(vec3 p){vec2 e=p.xz;float a=dot(S0.xz,S0.xz),b=dot(e,S0.xz),c=dot(e,e)-1.,h=b*b-a*c;if(h<0.)return 0.;vec3 w=p+S0*((-b-sqrt(h))/a),n;return smoothstep(-.005,.005,nd(w,n));}
vec3 light(vec3 p,int m,vec4 b,float blur){vec3 n=odec(b.rg),al=b.b*b.b*(m==0?vec3(1.02,.99,.95):vec3(1.03,1.,.955));float ao=b.a*1.6;
 float dr=hole(p,.035+.05*length(p-vec3(0,WT+1.,0))+blur),nl=dot(n,S0);dr*=m==2?mix(.62,1.,smoothstep(0.,.8,nl)):max(nl,0.);if(m==3)dr*=seen(p);dr*=mix(.8,1.,min(ao,1.));
 vec3 L_=CC-p;float d2=dot(L_,L_);vec3 l=L_/sqrt(d2+1e-5);float bo=(max(dot(n,l),0.)*.75+.25)*(max(dot(CN,-l),0.)*.9+.1)/(d2+.07);
 float sky=max(dot(n,normalize(vec3(0,WT+1.,0)-p)),0.)*.7+.3;
 vec3 T_=PP-p;float sd=dot(T_,T_);T_/=sqrt(sd);float pic=(max(dot(n,T_),0.)*.7+.3)*max(T_.z*.9+.1,0.)/(sd+.10);
 return al*(SC_*.40*dr+SC_*vec3(1.,.80,.60)*bo*.0215*ao+vec3(.30,.55,1.)*mix(.135,.40,L)*sky*ao+vec3(1.,.95,.88)*.25*L*ao+PC*pic*.32*ao);}
float sg(vec2 p,vec2 a,vec2 b,float r){vec2 d=b-a;return length(p-a-d*clamp(dot(p-a,d)/dot(d,d),0.,1.))-r;}
// a stone worker's stepladder left on the floor, seen a little from the side. x = distance, y = 1 on the front pair, 0 behind
vec2 ladder(vec2 b){float bk_=min(sg(b,vec2(.03,.985),vec2(.215,.055),.0085),sg(b,vec2(.085,.985),vec2(.335,.085),.0085));bk_=min(bk_,min(sg(b,vec2(.150,.38),vec2(.250,.40),.006),sg(b,vec2(.095,.66),vec2(.170,.67),.006)));
 float fr=min(sg(b,vec2(-.035,1.),vec2(-.150,.0),.0125),sg(b,vec2(.062,1.),vec2(.110,-.018),.0125));for(int i=0;i<7;i++){float y=.12+float(i)*.125;fr=min(fr,sg(b,vec2(mix(-.150,-.035,y),y),vec2(mix(.110,.062,y),y-.012*(1.-y)),.0085));}
 fr=min(fr,sg(b,vec2(-.050,1.005),vec2(.098,1.002),.0145));fr=min(fr,sg(b,vec2(.012,.94),vec2(.018,.78),.0035));vec2 r=b-vec2(.018,.745);fr=min(fr,max(abs(r.x)-.030-.12*max(r.y+.03,0.),abs(r.y)-.040));return vec2(min(fr,bk_),fr<bk_?1.:0.);}
void main(){vec2 p=P;float f=800.*k;vec3 d=look(p);CN=CC.y<.001?vec3(0,1,0):CC.y<WT?vec3(-CC.x,0,-CC.z):vec3(0,WT,0)-CC;
 SC_=mix(vec3(13.,9.2,5.6),vec3(18.,15.4,12.),smoothstep(.6,.95,S0.y))*(1.+.16*(E-.5));PC=covAt(vec2(.5),7.);PP=vec3(0.,.38,.93);
 int m;float t=shell(eye,d,m),n0=gN;vec3 q=eye+d*t;vec4 bk0=texelFetch(bk,min(ivec2(gl_FragCoord.xy),textureSize(bk,0)-1),0);
 if(m==0){vec2 g=(q.xz-man)/.285,a=man-CC.xz;float al=length(a),fl=CC.y<.001?1.:0.;a=mix(al>.05?a/al:vec2(0.),normalize(-S0.xz),fl);float len=mix(1.5,length(S0.xz)/S0.y,fl)*1.,d1=1e9,v=clamp(dot(g,a)/len,0.,1.);
  for(int i=0;i<4;i++){vec2 r0=i==0?vec2(-.15,0.):i==1?vec2(.11,-.03):i==2?vec2(.215,.22):vec2(.335,.18),r1=i==0||i==2?vec2(-.02,.1):vec2(.07,.1);d1=min(d1,sg(g,r0,r1+a*len,.012));}
  float sf=.012+.10*v*mix(1.6,.5,fl);bk0.a*=1.-mix(.38,.80,fl)*(1.-smoothstep(-sf,sf,d1))*(1.-.6*v);}
 vec3 col=light(q,m,bk0,0.);
 // the edge of a niche: both stones are lit and mixed inside one pixel
 if(m==1||m==3){float w=t/f/S*1.1,a=clamp(n0/w+.5,0.,1.);if(a>0.&&a<1.){int mo;gF=m==1?2:1;float to=shell(eye,d,mo);gF=0;vec3 qo=eye+d*to;vec3 co=light(qo,mo,vec4(oenc(gnorm(qo,mo)),bk0.b,mo==3?.30:.58),0.);col=mix(m==1?col:co,m==1?co:col,a);}}
 float Z=.95-eye.z;vec2 A=vec2(eye.x+(scr.x-cx)*Z/f,eye.y+(hz-scr.y)*Z/f),B=vec2(eye.x+(scr.x+scr.z-cx)*Z/f,eye.y+(hz-scr.y-scr.w)*Z/f);
 if(m==0){ // polished floor. the room is convex, so what the floor mirrors is already in the bake: project it back
  vec3 rd=vec3(d.x,-d.y,d.z);int m2;float t2=shell(q+vec3(0,1e-4,0),rd,m2);vec3 q2=q+rd*t2,v2=q2-eye;vec2 s2=vec2(cx+v2.x/v2.z*f,hz-v2.y/v2.z*f),u2=vec2(s2.x/R.x,1.-s2.y/R.y);float in3=smoothstep(0.,.05,min(min(u2.x,1.-u2.x),min(u2.y,1.-u2.y)))*step(.05,v2.z);
  vec4 b2=mix(vec4(oenc(gnorm(q2,m2)),.66,.42),texture(bk,clamp(u2,.001,.999)),in3);if(m2==2)b2=mix(b2,vec4(oenc(gnorm(q2,m2)),.64,.40),.75);
  float F=.028+.55*pow(1.-max(-d.y,0.),5.);vec3 rc=light(q2,m2==3?1:m2,b2,.22);float tz=(.95-q.z)/rd.z;vec3 h=q+rd*tz;vec2 uv=(h.xy-A)/(B-A);if(q.z<.94){vec2 e=smoothstep(-.05,.05,uv)*smoothstep(-.05,.05,1.-uv);rc=mix(rc,covAt(uv,mix(5.6,8.,V)),e.x*e.y*mix(1.,.35,smoothstep(.75,.15,uv.y)));}
  col+=min(rc,vec3(5.))*F*.75;}
 // the opening: a wall two metres thick, jambs lit by what stands in it, one vanishing point
 {vec2 vp=vec2(cx,hz),A1=scr.xy-1.5*k,B1=scr.xy+scr.zw+1.5*k,A2=min(mix(vp,A1,1.13),A1-9.*k),B2=max(mix(vp,B1,1.13),B1+9.*k),o1=max(A2-p,p-B2),i1=max(A1-p,p-B1);float od=max(o1.x,o1.y),id=max(i1.x,i1.y);
  if(od<6.*k){vec4 u4=vec4((A1-p)/(A1-A2),(p-B1)/(B2-B1));float hx=max(u4.x,u4.z),hy=max(u4.y,u4.w),dp=max(hx,hy);bool ver=hx>hy;vec2 uv=clamp((p-scr.xy)/scr.zw,0.,1.);vec3 near=mix(covAt(uv,5.),covAt(uv,6.),.5),jm=vec3(1.03,1.,.955)*mix(.45,.52,fbm(p/k*.05));
   jm*=near*(1.05*exp(-dp*1.5)+.10)+SC_*.0045*(ver?.7:p.y>B1.y?1.4:.2)*dp+vec3(.30,.55,1.)*(.035+.2*L)*dp;jm*=mix(.6,1.,smoothstep(0.,.12,abs(hx-hy)));if(id<0.)jm*=.1;col=mix(col,jm,clamp(-od*S+.5,0.,1.));}}
 // light in the air: the ray against the slanted column of sun is, seen along the sun, a line against a circle
 {vec2 o2=eye.xz+S0.xz*(WT+1.-eye.y)/S0.y,dd=d.xz-S0.xz*d.y/S0.y;float a=dot(dd,dd),b=dot(o2,dd),c=dot(o2,o2)-OC*OC,h=b*b-a*c;if(h>0.){float r0=max((-b-sqrt(h))/a,0.),r1=min((-b+sqrt(h))/a,t);if(r1>r0){vec3 md=eye+d*(r0+r1)*.5;float du=.72+.56*(vn(md.xy*7.+vec2(T*.03,-T*.016))*.65+.35*vn(md.xy*17.-T*.02)),mu=dot(d,S0),vx=max(max(scr.x-p.x,p.x-scr.x-scr.z),max(scr.y-p.y,p.y-scr.y-scr.w))/k;col+=SC_*(r1-r0)*.0085*du*(1.+.6*mu*mu)*smoothstep(0.,70.,vx);}}}
 {float Zm=man.y-eye.z,H=.285*f/Zm;vec2 g=vec2(cx+(man.x-eye.x)/Zm*f,hz+eye.y/Zm*f),b=(p-g)/H*vec2(1.,-1.);if(b.x>-.2&&b.x<.4&&b.y>-.06&&b.y<1.06){vec2 e=ladder(b);float a=clamp(-e.x*H*S+.5,0.,1.);vec3 wp=vec3(man.x+b.x*.285,max(b.y,.0)*.285,man.y-.02),ld=CC-wp;float d2=dot(ld,ld),gr=.75+.4*vn(vec2(b.x*90.,b.y*14.));vec3 w=mix(vec3(.115,.085,.055),vec3(.27,.205,.14),e.y)*gr;
   vec3 c2=w*(SC_*hole(wp,.10)*.30+SC_*vec3(1.,.80,.60)*(.016/(d2+.07))+vec3(.30,.55,1.)*mix(.07,.30,L)+vec3(.2*L)+PC*.05);c2*=mix(.55,1.,smoothstep(0.,.25,b.y));col=mix(col,c2,a);}}
 col*=1.-.42*smoothstep(.5,1.1,length((p-R*.5)/max(R.x,R.y)));col*=mix(1.,.62,smoothstep(hz+eye.y/1.82*f+40.*k,R.y,p.y)*(1.-.6*L));
 vec3 v=out3(tone(col*mix(1.,1.25,L)));v+=(h1(gl_FragCoord.xy)-.5)/180.;o=vec4(v,1.);}`
})()
export default SC.dome
