const SC = {};
{const HEAD=`uniform float yF,sc,k,tall,y1;uniform vec4 quiet;const float Z0=6.,EYE=1.6,HC=8.5,RS=.0118;
float cut(float d){return clamp(d*S+.5,0.,1.);}
float box(vec2 p,vec2 a,vec2 b){vec2 d=abs(p-(a+b)*.5)-(b-a)*.5;return length(max(d,0.))+min(max(d.x,d.y),0.);}
vec3 sun,e1,e2;vec2 moon;
// share of the sun seen through one gap: a in sun radii, s softness
float face(vec2 a,float s){return smoothstep(1.+s,1.-s,length(a))*smoothstep(1.03,1.03+1.6*s,length(a-moon)+.0*s);}
const vec2 Q0=vec2(-20.,-3.),QS=vec2(40.,22.);
float leafAt(vec2 g){return smoothstep(.42,.60,fbm(g*.62+3.))*smoothstep(.36,.54,fbm(g*.20+11.));}
float leaf(vec2 g){return textureLod(bk,(g-Q0)/QS,0.).a;}
// sunlight at a point of the yard: follow the ray up to the leaves
float dapple(vec3 w,out float open){float sum=0.;open=leaf(w.xz+sun.xz*(HC-w.y)/sun.y);
 for(int l=0;l<3;l++){float fl=float(l),hc=l==0?13.:l==1?8.5:5.6,t=(hc-w.y)/sun.y,cs=l==0?.62:l==1?.52:.42,rl=t*RS;vec2 q=w.xz+sun.xz*t+(l==2?.016:.03)*vec2(sin(T*.7+w.x+fl),sin(T*.9+w.z*1.3)),c=floor(q/cs),q0=w.xz+sun.xz*(HC-w.y)/sun.y;
  for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){vec2 id=c+vec2(i,j);float b=h1(id+fl*83.+4.);if(b>(l==0?.98:l==1?.942:.212))continue;vec2 u=vec2(h1(id+fl*31.),h1(id+fl*57.+9.)),g=(id+.12+.76*u)*cs;
   // one crown: the thickness of the leaves is read where the ray passes the middle layer
   float dn=leaf(g+(q0-q)),on=smoothstep(b,b+.10,l==0?.02+.96*dn*dn:l==1?.012+.93*dn:.012+.20*dn);if(on<=0.)continue;
   vec3 D=vec3(g.x-q.x,0.,g.y-q.y);float sz=l==1?.78+.55*h1(id+7.):1.,sf=l==0?.55:l==1?.16+.34*h1(id+3.):.14;vec2 a=vec2(dot(D,e1),dot(D,e2))/(rl*sz);sum+=face(a,sf)*(l==0?.60:l==1?.92:1.0)*(.45+.9*h1(id+fl*19.))*on;}}
 return sum;}
float nf(vec2 p){return .5;}float nv(vec2 p){return .5;}
`,
// once per window size, no song in it: rgb = what everything is made of, a = how open the crown is, laid out over the crown
BAKE=`void main(){vec2 p=P;float near=0.,tw=0.;float cx=R.x*.5;
 // the sun goes from high noon to late afternoon
 float az=mix(-.70,.66,X),el=mix(1.00,.64,X);sun=normalize(vec3(-sin(az)*cos(el)*1.0,sin(el),cos(az)*cos(el)));e1=normalize(cross(vec3(0.,1.,0.),sun));e2=cross(sun,e1);
 float ph=(X-.5)*2.;float mo=ph*2.12;moon=mo*vec2(.92,.39);float am=abs(mo);float A=clamp(1.-(2.*acos(clamp(am*.5,0.,1.))-am*sqrt(max(0.,1.-am*am*.25)))/3.14159,0.,1.);
 float dusk=1.-smoothstep(0.,.16,A);
 float yE=yF-EYE*sc;bool fl=p.y>yF;float z=fl?Z0*EYE*sc/(p.y-yE):Z0;vec3 w=fl?vec3((p.x-cx)/sc*z/Z0,0.,Z0-z):vec3((p.x-cx)/sc,(yF-p.y)/sc,0.);vec3 n=fl?vec3(0.,1.,0.):vec3(0.,0.,1.);
 vec3 hue=C2/(max(max(C2.r,C2.g),C2.b)+.03),paint=mix(vec3(.20,.27,.25),mix(vec3(dot(hue,vec3(.3,.6,.1))),hue,.4)*.30,.55)+.02;
 vec3 al;float shade=1.;
 if(fl){ // stone flags
  vec2 q=vec2(w.x,w.z);float row=floor(q.y/.62);vec2 u=vec2(q.x/.95+.5*mod(row,2.)+.13*h1(vec2(row,3.)),q.y/.62),id=floor(u),f=fract(u);float fw=fwidth(q.y/.62)*1.2,fx=fwidth(q.x/.95)*1.2,j=min(smoothstep(.0,.018+fx,f.x)*smoothstep(1.,.982-fx,f.x),smoothstep(0.,.03+fw,f.y)*smoothstep(1.,.97-fw,f.y));
  al=vec3(.50,.46,.40)*(.70+.42*h1(id))*(.80+.42*fbm(q*4.))*mix(vec3(1.),vec3(.95,1.,1.04),h1(id+7.));al*=mix(.60+.25*vn(q*3.),1.,j);float ao=1.-exp(-w.z*2.6);al*=.55+.45*ao;}
 else{float st=fbm(w.xy*vec2(1.1,.7)),gr=fbm(w.xy*9.);al=vec3(.80,.765,.70)*(.86+.18*st)*(.94+.12*gr);float low=exp(-w.y*2.1);al*=mix(vec3(1.),vec3(.70,.70,.66),low*(.45+.75*fbm(w.xy*vec2(2.6,5.))));al*=1.-.10*smoothstep(.64,.70,fbm(w.xy*vec2(3.2,.6)+5.));{float m1=fbm(w.xy*vec2(.55,.75)+vec2(8.,2.)),pt=smoothstep(.560,.566,m1+.05*vn(w.xy*9.));al*=mix(vec3(1.),vec3(.93,.90,.86),pt);al*=1.-.16*exp(-pow((m1+.05*vn(w.xy*9.)-.563)/.004,2.));float cr=w.x-1.75-.10*sin(w.y*3.)-.16*(vn(vec2(w.y*4.,2.))-.5)-.05*vn(vec2(w.y*17.,1.));al*=1.-.40*smoothstep(.007,.002,abs(cr))*smoothstep(1.25,1.6,w.y)*smoothstep(3.6,2.9,w.y);al=mix(al,vec3(.46,.33,.25)*(.7+.5*fbm(w.xy*7.)),smoothstep(.655,.665,fbm(w.xy*vec2(1.5,2.2)+vec2(20.,1.)))*smoothstep(1.3,.5,w.y));}
  float pl=.34+.02*vn(vec2(w.x*3.,1.));al=mix(al*vec3(.62,.60,.58),al,smoothstep(pl-.008,pl+.008,w.y));}
 // --- things on the wall, in pixels
 float glow=0.,inside=0.,warm=0.;vec2 a0=scr.xy,a1=scr.xy+scr.zw;float rv=20.*k;vec3 emi=vec3(0.);vec2 ds=vec2(sun.x,-sun.y)/sun.z*sc;
 if(!fl){
  float ov=.62*sun.y/sun.z,top=yF/sc;shade*=smoothstep(top-ov-.03,top-ov-.10,w.y);
  float shw=scr.z*.5+rv*.4;if(tall>.5)shw=rv*1.2;for(int s=0;s<2;s++){float sw2=s==0?shw:shw*.58,x0=s==0?a0.x-rv-sw2:a1.x+rv,sk=s==0?0.:(p.x-x0)/sw2;vec2 b0=vec2(x0,a0.y-rv+(s==0?3.*k:-7.*k*sk)),b1=vec2(x0+sw2,a1.y+rv*.5+(s==0?3.*k:9.*k*sk));float d=box(p,b0,b1);
   float sd=box(p+ds*(s==0?.07:.07+.30*clamp(sk,0.,1.)),b0,b1);if(d>0.)shade*=smoothstep(-2.*k,2.5*k,sd);
   if(d<0.){float rail=max(step(-16.*k,d),step(abs(p.y-mix(b0.y,b1.y,.54)),7.*k));float ly=(p.y-b0.y+(s==0?1.6:2.2)*k*sin(p.x*.02/k+floor((p.y-b0.y)/(9.5*k))*1.7))/(9.5*k),lf=fract(ly);if(s==0&&abs(floor(ly)-31.)<.5&&p.x>b0.x+shw*.45)lf=.0;vec3 pa=vec3(.25)*(.80+.35*fbm(vec2(p.x*.02,p.y*.25)/k+float(s)*9.));pa=mix(pa,vec3(.55,.52,.46),smoothstep(.66,.76,fbm(p/k*vec2(.05,.16)+20.))*.6);al=mix(pa*(.50+.75*lf)*smoothstep(1.,.86,lf),pa*1.08,rail);al*=.55+.45*smoothstep(0.,2.5*k,-d);if(s==1)al*=.74;}}
  float o_=box(p,a0-rv,a1+vec2(rv,rv*.35));if(o_<0.){float dx=max(a0.x-p.x,p.x-a1.x),dy=max(a0.y-p.y,p.y-a1.y);inside=1.;al=vec3(.74,.71,.66);shade=0.;al*=dy>dx?.62:.80;if(dx<=0.&&dy<=0.)al=vec3(.02);glow+=1.15*exp(-max(max(dx,dy),0.)/(26.*k));}
  vec2 s0=vec2(a0.x-rv-10.*k,a1.y+rv*.35),s1=vec2(a1.x+rv+10.*k,a1.y+rv*.35+13.*k);float sd=box(p,s0,s1);if(sd<0.){al=vec3(.62,.59,.54)*(.8+.3*fbm(p/k*.08))*(p.y<s0.y+4.*k?1.25:.86);glow+=p.y<s0.y+4.*k?1.3:.25;}else shade*=1.-(1.-smoothstep(-3.*k,3.*k,box(p+ds*.10,s0,s1)))*step(s1.y-1.,p.y);
  if(tall<.5){vec2 d0=vec2(R.x*.782,yF-2.28*sc),d1=d0+vec2(1.12*sc,2.28*sc);float dd=box(p,d0-12.*k,d1+vec2(12.*k,40.*k));if(dd<0.){al=vec3(.60,.57,.52)*(.85+.3*fbm(p/k*.07));shade*=.9;}
   float di=box(p,d0,d1+vec2(0.,40.));if(di<0.){vec2 vp=vec2(mix(d0.x,d1.x,.40),yE);float zz=2.3;vec2 e0=vp+(d0-vp)/zz,e3=vp+(d1-vp)/zz;shade=0.;inside=1.;float m=clamp(max((e0.y-p.y)/(e0.y-d0.y),max((e0.x-p.x)/(e0.x-d0.x),(p.x-e3.x)/(d1.x-e3.x))),0.,1.);al=vec3(.30,.27,.24)*(.10+.55*m*m);al*=vec3(.9,.95,1.)*.8;vec2 f=(p-e0)/(e3-e0);if(f.x>0.&&f.x<1.&&f.y<1.&&f.y>0.)al=vec3(.16,.145,.13)*(.75+.35*f.x);if(p.y>e3.y)al=vec3(.20,.17,.14)*(.6+.5*smoothstep(e3.y,d1.y,p.y));warm=1.2-.6*abs(f.x-.2);}}
 }
  near=0.;if(tall<.5){float ty=p.y/R.y;tw=(46.+26.*pow(ty,3.)+10.*pow(1.-ty,4.)*6.)*k+7.*k*vn(vec2(p.y*.012/k,3.))+16.*k*sin(ty*3.+.4);near=cut(tw-p.x);float bx2=p.x/k,by=p.y/k-(16.+11.*sin(bx2*.0042+.6)+5.*sin(bx2*.013));near=max(near,cut((mix(7.,1.2,clamp(bx2/1250.,0.,1.))-abs(by))*k));}
 if(near>0.)al=mix(al,vec3(.10,.075,.055)*(.5+fbm(p/k*vec2(.11,.018))),near);vec2 g=Q0+QS*gl_FragCoord.xy/(R*S);o=vec4(sqrt(clamp(al,0.,1.)),leafAt(g));}`,
// every frame: where the sun is, what the moon leaves of it, which gaps this point sees
MAIN=`void main(){vec2 p=P;float near=0.,tw=0.;float cx=R.x*.5;
 // the sun goes from high noon to late afternoon
 float az=mix(-.70,.66,X),el=mix(1.00,.64,X);sun=normalize(vec3(-sin(az)*cos(el)*1.0,sin(el),cos(az)*cos(el)));e1=normalize(cross(vec3(0.,1.,0.),sun));e2=cross(sun,e1);
 float ph=(X-.5)*2.;float mo=ph*2.12;moon=mo*vec2(.92,.39);float am=abs(mo);float A=clamp(1.-(2.*acos(clamp(am*.5,0.,1.))-am*sqrt(max(0.,1.-am*am*.25)))/3.14159,0.,1.);
 float dusk=1.-smoothstep(0.,.16,A);
 float yE=yF-EYE*sc;bool fl=p.y>yF;float z=fl?Z0*EYE*sc/(p.y-yE):Z0;vec3 w=fl?vec3((p.x-cx)/sc*z/Z0,0.,Z0-z):vec3((p.x-cx)/sc,(yF-p.y)/sc,0.);vec3 n=fl?vec3(0.,1.,0.):vec3(0.,0.,1.);
 vec3 hue=C2/(max(max(C2.r,C2.g),C2.b)+.03),paint=mix(vec3(.20,.27,.25),mix(vec3(dot(hue,vec3(.3,.6,.1))),hue,.4)*.30,.55)+.02;
 vec3 al;float shade=1.;
 if(fl){ // stone flags
  vec2 q=vec2(w.x,w.z);float row=floor(q.y/.62);vec2 u=vec2(q.x/.95+.5*mod(row,2.)+.13*h1(vec2(row,3.)),q.y/.62),id=floor(u),f=fract(u);float fw=fwidth(q.y/.62)*1.2,fx=fwidth(q.x/.95)*1.2,j=min(smoothstep(.0,.018+fx,f.x)*smoothstep(1.,.982-fx,f.x),smoothstep(0.,.03+fw,f.y)*smoothstep(1.,.97-fw,f.y));
  al=vec3(.50,.46,.40)*(.70+.42*h1(id))*(.80+.42*nf(q*4.))*mix(vec3(1.),vec3(.95,1.,1.04),h1(id+7.));al*=mix(.60+.25*nv(q*3.),1.,j);float ao=1.-exp(-w.z*2.6);al*=.55+.45*ao;}
 else{float st=nf(w.xy*vec2(1.1,.7)),gr=nf(w.xy*9.);al=vec3(.80,.765,.70)*(.86+.18*st)*(.94+.12*gr);float low=exp(-w.y*2.1);al*=mix(vec3(1.),vec3(.70,.70,.66),low*(.45+.75*nf(w.xy*vec2(2.6,5.))));al*=1.-.10*smoothstep(.64,.70,nf(w.xy*vec2(3.2,.6)+5.));{float m1=nf(w.xy*vec2(.55,.75)+vec2(8.,2.)),pt=smoothstep(.560,.566,m1+.05*nv(w.xy*9.));al*=mix(vec3(1.),vec3(.93,.90,.86),pt);al*=1.-.16*exp(-pow((m1+.05*nv(w.xy*9.)-.563)/.004,2.));float cr=w.x-1.75-.10*sin(w.y*3.)-.16*(nv(vec2(w.y*4.,2.))-.5)-.05*nv(vec2(w.y*17.,1.));al*=1.-.40*smoothstep(.007,.002,abs(cr))*smoothstep(1.25,1.6,w.y)*smoothstep(3.6,2.9,w.y);al=mix(al,vec3(.46,.33,.25)*(.7+.5*nf(w.xy*7.)),smoothstep(.655,.665,nf(w.xy*vec2(1.5,2.2)+vec2(20.,1.)))*smoothstep(1.3,.5,w.y));}
  float pl=.34+.02*nv(vec2(w.x*3.,1.));al=mix(al*vec3(.62,.60,.58),al,smoothstep(pl-.008,pl+.008,w.y));}
 // --- things on the wall, in pixels
 float glow=0.,inside=0.,warm=0.,shut=0.;vec2 a0=scr.xy,a1=scr.xy+scr.zw;float rv=20.*k;vec3 emi=vec3(0.);vec2 ds=vec2(sun.x,-sun.y)/sun.z*sc;
 if(!fl){
  float ov=.62*sun.y/sun.z,top=yF/sc;shade*=smoothstep(top-ov-.03,top-ov-.10,w.y);
  float shw=scr.z*.5+rv*.4;if(tall>.5)shw=rv*1.2;for(int s=0;s<2;s++){float sw2=s==0?shw:shw*.58,x0=s==0?a0.x-rv-sw2:a1.x+rv,sk=s==0?0.:(p.x-x0)/sw2;vec2 b0=vec2(x0,a0.y-rv+(s==0?3.*k:-7.*k*sk)),b1=vec2(x0+sw2,a1.y+rv*.5+(s==0?3.*k:9.*k*sk));float d=box(p,b0,b1);
   float sd=box(p+ds*(s==0?.07:.07+.30*clamp(sk,0.,1.)),b0,b1);if(d>0.)shade*=smoothstep(-2.*k,2.5*k,sd);
   if(d<0.){shut=1.;float rail=max(step(-16.*k,d),step(abs(p.y-mix(b0.y,b1.y,.54)),7.*k));float ly=(p.y-b0.y+(s==0?1.6:2.2)*k*sin(p.x*.02/k+floor((p.y-b0.y)/(9.5*k))*1.7))/(9.5*k),lf=fract(ly);if(s==0&&abs(floor(ly)-31.)<.5&&p.x>b0.x+shw*.45)lf=.0;vec3 pa=paint*(.80+.35*nf(vec2(p.x*.02,p.y*.25)/k+float(s)*9.));pa=mix(pa,vec3(.55,.52,.46),smoothstep(.66,.76,nf(p/k*vec2(.05,.16)+20.))*.6);al=mix(pa*(.50+.75*lf)*smoothstep(1.,.86,lf),pa*1.08,rail);al*=.55+.45*smoothstep(0.,2.5*k,-d);if(s==1)al*=.74;}}
  float o_=box(p,a0-rv,a1+vec2(rv,rv*.35));if(o_<0.){float dx=max(a0.x-p.x,p.x-a1.x),dy=max(a0.y-p.y,p.y-a1.y);inside=1.;al=vec3(.74,.71,.66);shade=0.;al*=dy>dx?.62:.80;if(dx<=0.&&dy<=0.)al=vec3(.02);glow+=1.15*exp(-max(max(dx,dy),0.)/(26.*k));}
  vec2 s0=vec2(a0.x-rv-10.*k,a1.y+rv*.35),s1=vec2(a1.x+rv+10.*k,a1.y+rv*.35+13.*k);float sd=box(p,s0,s1);if(sd<0.){al=vec3(.62,.59,.54)*(.8+.3*nf(p/k*.08))*(p.y<s0.y+4.*k?1.25:.86);glow+=p.y<s0.y+4.*k?1.3:.25;}else shade*=1.-(1.-smoothstep(-3.*k,3.*k,box(p+ds*.10,s0,s1)))*step(s1.y-1.,p.y);
  if(tall<.5){vec2 d0=vec2(R.x*.782,yF-2.28*sc),d1=d0+vec2(1.12*sc,2.28*sc);float dd=box(p,d0-12.*k,d1+vec2(12.*k,40.*k));if(dd<0.){al=vec3(.60,.57,.52)*(.85+.3*nf(p/k*.07));shade*=.9;}
   float di=box(p,d0,d1+vec2(0.,40.));if(di<0.){vec2 vp=vec2(mix(d0.x,d1.x,.40),yE);float zz=2.3;vec2 e0=vp+(d0-vp)/zz,e3=vp+(d1-vp)/zz;shade=0.;inside=1.;float m=clamp(max((e0.y-p.y)/(e0.y-d0.y),max((e0.x-p.x)/(e0.x-d0.x),(p.x-e3.x)/(d1.x-e3.x))),0.,1.);al=vec3(.30,.27,.24)*(.10+.55*m*m);al*=vec3(.9,.95,1.)*.8;vec2 f=(p-e0)/(e3-e0);if(f.x>0.&&f.x<1.&&f.y<1.&&f.y>0.)al=vec3(.16,.145,.13)*(.75+.35*f.x);if(p.y>e3.y)al=vec3(.20,.17,.14)*(.6+.5*smoothstep(e3.y,d1.y,p.y));warm=1.2-.6*abs(f.x-.2);}}
 }
  near=0.;if(tall<.5){float ty=p.y/R.y;tw=(46.+26.*pow(ty,3.)+10.*pow(1.-ty,4.)*6.)*k+7.*k*vn(vec2(p.y*.012/k,3.))+16.*k*sin(ty*3.+.4);near=cut(tw-p.x);float bx2=p.x/k,by=p.y/k-(16.+11.*sin(bx2*.0042+.6)+5.*sin(bx2*.013));near=max(near,cut((mix(7.,1.2,clamp(bx2/1250.,0.,1.))-abs(by))*k));}
 vec3 al0=texelFetch(bk,ivec2(gl_FragCoord.xy),0).rgb;al0*=al0;if(shut>.5&&near<.5)al0*=paint*4.;al=al0;emi+=al*vec3(1.,.55,.24)*.62*(1.-smoothstep(0.,.30,A))*warm;

 float op,dp=dapple(w,op);dp=1.55*dp/(1.+.42*dp);
 // the one big gap: its spot is the place in the song
 {float zz=Z0*EYE*sc/(y1-yE);vec3 hp=vec3(mix(-.445,.445,X)*R.x/sc*zz/Z0,0.,Z0-zz);float t=HC/sun.y;vec2 g=hp.xz+sun.xz*t;float t2=(HC-w.y)/sun.y;vec2 q=w.xz+sun.xz*t2;vec3 D=vec3(g.x-q.x,0.,g.y-q.y);vec2 a=vec2(dot(D,e1),dot(D,e2))/(t2*RS*1.75);dp*=mix(.10,1.,smoothstep(1.6,3.6,length(a*vec2(.8,1.5))));dp+=face(a,.08)*1.9;}
 // shade kept over the words and, thinner, over the keys
 float qt=smoothstep(26.*k,-14.*k,box(p,quiet.xy,quiet.zw));dp*=1.-.97*qt;dp*=mix(1.,.30,smoothstep(R.y-128.*k,R.y-92.*k,p.y));
 float nl=max(dot(n,sun),0.);
 // chair somebody has just left; in portrait a stool, a back would be cut by the window
 float ch=0.;{vec2 c0=vec2(R.x*mix(.655,.8,tall),yF+20.*k),q=(p-c0)/k;float d=box(q,vec2(-31.,-66.),vec2(31.,-60.));d=min(d,box(q,vec2(-30.,-62.),vec2(-25.5,0.)));d=min(d,box(q,vec2(25.5,-62.),vec2(30.,0.)));d=min(d,box(q,vec2(-24.,-60.),vec2(-20.5,-13.)));d=min(d,box(q,vec2(20.5,-60.),vec2(24.,-13.)));d=min(d,box(q,vec2(-29.,-128.),vec2(-25.,-60.)));d=min(d,box(q,vec2(25.,-128.),vec2(29.,-60.)));for(int i=0;i<3;i++)d=min(d,box(q,vec2(-28.,-124.+float(i)*17.),vec2(28.,-116.+float(i)*17.)));d=min(d,box(q,vec2(-28.,-24.),vec2(28.,-21.)));if(tall>.5)d=max(d,-66.-q.y);ch=cut(-d*k);
  // its shadow: follow the ray to the plane of the back rest
  float zc=.55,u=(zc-w.z)/sun.z;if(u>0.){vec2 h=vec2(w.x,w.y)+sun.xy*u;vec2 q=vec2((h.x-(c0.x-cx)/sc*.93)*sc/k*1.02,-h.y*sc/k*1.02);float d=min(box(q,vec2(-31.,-66.),vec2(31.,-60.)),min(box(q,vec2(-30.,-126.),vec2(-25.,0.)),box(q,vec2(25.,-126.),vec2(30.,0.))));for(int i=0;i<3;i++)d=min(d,box(q,vec2(-28.,-124.+float(i)*17.),vec2(28.,-116.+float(i)*17.)));if(tall>.5)d=max(d,-66.-q.y);shade*=mix(1.,smoothstep(-2.5,3.,d),1.-ch);}}
 if(ch>0.){al=mix(al,vec3(.20,.13,.085),ch);shade=mix(shade,.8,ch);nl=mix(nl,.7,ch);inside*=1.-ch;emi*=1.-ch;}
 vec3 sunc=mix(vec3(1.,.94,.82),vec3(1.,.63,.31),pow(X,3.))*mix(4.6,3.5,X*X)*mix(.55,1.,L)*smoothstep(.006,.05,A),skyc=mix(vec3(.016,.030,.070),mix(vec3(.150,.200,.330),vec3(.150,.140,.235),X*X)*mix(.62,1.,L),pow(A,.7));
 float expo=mix(1.05,1.9,1.-smoothstep(0.,.75,A));
 vec3 c=al*(skyc*(inside>.5?.45:.62+.35*op)*(1.-.22*qt)+vec3(.13,.095,.06)*pow(A,.7)*(fl?.7:.55)+sunc*nl*shade*dp*.62*(1.-inside));
 // the picture as a lamp
 vec3 lamp=mix(C1,C2,.7)*1.35+C3*.10+vec3(.045,.036,.026);lamp=mix(vec3(dot(lamp,vec3(.3,.6,.1))),lamp,1.35);lamp=max(lamp,0.)/(1.+.5*max(lamp.r,max(lamp.g,lamp.b)));vec2 lc=scr.xy+scr.zw*.5;float ld;if(fl){vec3 lw=vec3((lc.x-cx)/sc,(yF-lc.y)/sc,0.);vec3 v=w-lw;ld=3.4*max(v.z,0.)*lw.y/pow(dot(v,v)+.3,1.5)*.9;vec2 fw=vec2(max(abs(v.x)-scr.z*.5/sc,0.),v.z);ld*=mix(.05,1.,exp(-dot(fw,fw)/2.6));}else ld=.030*exp(-max(box(p,a0-rv,a1+rv),0.)/(120.*k));
 if(near>0.){vec3 tc=al0;c=mix(c,tc*(skyc*.5+sunc*.05*A+lamp*.10*mix(.1,1.,dusk)*smoothstep(tw-60.*k,tw,p.x)*step(p.x,tw))+tc*sunc*.35*smoothstep(tw-9.*k,tw,p.x)*step(p.x,tw+k)*op*A,near);}
 {vec3 e=al*lamp*(ld+glow)*mix(.16,2.3,1.-smoothstep(0.,.45,A));if(fl)e/=1.+7.*dot(e,vec3(.2,.7,.1));c+=(1.-near)*e;}c+=emi*(1.-near);c*=expo;
 c=tone(c*.92);c=out3(c);c+=(h1(gl_FragCoord.xy)-.5)/200.;o=vec4(c,1.);}`;
// 蝕: a yard under a tree. Every spot of light is an image of the sun; the moon passes over it while the song runs.
SC.ecl={poster:.32,plot(w,h,o){const{r=1,long=false}=typeof o==='object'?o:{r:o},tall=h>w*1.05,k=tall?Math.min(w/420,h/820):Math.min(w/1280,h/820),yF=Math.round(h*(tall?.665:.735));let sw=480*k,sh=sw/r;if(r<1.4)sw=sh=370*k;if(tall){sw=Math.min(w-72*k,520*k);if(r>1.4)sw=Math.max(sw,Math.min(w-14,358));if(r<1.4)sw=Math.max(204,Math.min(sw,yF-(long?336:318)*k));sh=sw/r}const sc=(tall?112:150)*k,x=tall?(w-sw)/2:w*.40-sw/2,y=yF-(tall?70:88)*k-sh;
 const L={x,y,w:sw,h:sh,k,yF,sc,tall,W:w,H:h,y1:yF+(tall?64:58)*k,titlePx:Math.round((long?24:tall?34:38)*k),ink:'#fbf8f2'};
 // words stand on the wall where the crown is closed and nothing but shade falls
 if(tall){L.title={left:'24px',right:'24px',top:'54px'};L.line={left:'24px',right:'24px',top:54+(long?122:84)*k+'px'};L.quiet=[0,0,w,y-24*k]}
 else{L.title={right:44*k+'px',top:62*k+'px',textAlign:'right',maxWidth:w*.36+'px'};L.line={right:44*k+'px',top:(long?172:160)*k+'px',textAlign:'right',maxWidth:w*.36+'px'};L.out=x+sw+sc+26*k;L.quiet=[w*(long?.60:.735),30*k,w,240*k]}
 return L},
tag:(L,X)=>({x:L.W*(.055+.89*X)+(X>.82?-1:1)*(L.tall?56:58)*L.k,y:L.y1-2*L.k,left:X>.82}),at:(L,px)=>Math.max(0,Math.min(1,(px/L.W-.055)/.89)),
uni(gl,u,L){gl.uniform1f(u('yF'),L.yF);gl.uniform1f(u('y1'),L.y1);gl.uniform4f(u('quiet'),...L.quiet);gl.uniform1f(u('sc'),L.sc);gl.uniform1f(u('k'),L.k);gl.uniform1f(u('tall'),L.tall?1:0)},

get bake(){return HEAD+BAKE},get main(){return HEAD+MAIN}}
}
export default SC.ecl
