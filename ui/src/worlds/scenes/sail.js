const SC = {};
// 候潮: a flat-bottomed boat stands dry before sunrise and its sail is the picture. The tide is as long as the song; when it ends she floats.
// plot -> where everything stands; tag -> the waterline on the row of posts, which is "now"; at -> the song position under the hand.
// Bake (one RGBA8 texture, same size as the canvas, read with texelFetch for the land):
//   above the horizon: rgb = the boat, moved up by `lift` px (r dark, g cloth, b plank and rail light), a = cloud bars
//   below the horizon: rg = height of the sand (16 bit), b = light from the dawn on the ripples, a = tone of the sand
{const COMMON=`uniform float hz,wl,k,tall,lift;uniform vec2 hull;uniform vec4 row;
float cut(float d){return clamp(d*S+.5,0.,1.);}
float seg(vec2 p,vec2 a,vec2 b){vec2 d=b-a;return length(p-a-d*clamp(dot(p-a,d)/dot(d,d),0.,1.));}
float box(vec2 p,vec2 a,vec2 b){vec2 d=abs(p-(a+b)*.5)-(b-a)*.5;return length(max(d,0.))+min(max(d.x,d.y),0.);}
vec2 land(vec2 p){float y=(p.y-hz)/k+.35,z=760./y;return vec2((p.x-R.x*.5)/k*z/640.,z);}
// the bare slope is a function of the place on screen, so the shore walks evenly from the horizon to our feet
float slope(float yn){return mix(-.60,.60,sqrt(clamp(yn,0.,1.3)));}
float level(){return slope(mix(.012,row.w,X))+.22*smoothstep(.86,1.,X);}
`;
const plot=(w,h,o)=>{const{r=1,long=false}=typeof o==='object'?o:{r:o},tall=h>w*1.05,k=tall?Math.min(w/420,h/820):Math.min(w/1280,h/820),hz=Math.round(h*(tall?.65:.63)),wl=hz+22*k;let sw,sh;
 if(tall){sw=Math.min(w-68*k,520*k);if(r>1.4)sw=Math.max(sw,Math.min(w-14,358));if(r<1.4)sw=Math.max(204,Math.min(sw,hz-(long?366:310)*k));sh=sw/r}else{sw=r<1.4?372*k:478*k;sh=sw/r}
 const x=tall?(w-sw)/2:w*.355-sw/2,y=wl-(tall?92:90)*k-sh,hx=tall?Math.min(w*.5-6,Math.max(sw*.62,150*k)):Math.max(sw*.68,300*k),lift=wl-hz+9*k;
 // the row of posts: from the horizon towards us, clear of the centred keys and of the five small ones
 const L={x,y,w:sw,h:sh,k,tall,hz,wl,lift,hull:[hx,(tall?38:46)*k],xv:tall?w*.66:w*.600,xn:tall?w*.88:w*.792};L.reach=tall?.62:.80;L.row=[L.xv,hz,L.xn,L.reach];
  L.title=tall?{left:'24px',right:'24px',top:'54px',textAlign:'left'}:{right:44*k+'px',top:h*.105+'px',textAlign:'right',maxWidth:w-(x+sw)-90*k+'px'};
 L.line=tall?{left:'24px',right:'24px',top:54+(long?122:84)*k+'px'}:{right:44*k+'px',top:h*(long?.255:.245)+'px',textAlign:'right',maxWidth:w-(x+sw)-90*k+'px'};
 L.titlePx=Math.round((long?24:tall?34:38)*k);L.ink=l=>l>.5?'#1b2733':'#eef1f6';return L};
const inkOf=()=>0;
SC.sail={ink:(L,X,x,y,l)=>l>.5,poster:.62,plot(w,h,o){const L=plot(w,h,o),f=L.ink;L.inkAt=f;L.ink=f(inkOf());return L},
drop:30,dim:true,tag(L,X){const y=L.hz+(innerH(L)-L.hz)*(.012+(L.reach-.012)*X),u=(y-L.hz)/((innerH(L)-L.hz)*L.reach);return{x:L.xv+(L.xn-L.xv)*u-(8+18*u)*L.k,y:L.tall?y+12*L.k:y-2,left:!L.tall}},
at(L,px,py){const A=[L.xv,L.hz],B=[L.xn,L.hz+(innerH(L)-L.hz)*L.reach],dx=B[0]-A[0],dy=B[1]-A[1];const u=((px-A[0])*dx+(py-A[1])*dy)/(dx*dx+dy*dy);return Math.max(0,Math.min(1,(u*L.reach-.012)/(L.reach-.012)))},
uni(gl,u,L){for(const n of['hz','wl','k','lift'])gl.uniform1f(u(n),L[n]);gl.uniform1f(u('tall'),L.tall?1:0);gl.uniform1f(u('V'),0);gl.uniform2f(u('hull'),...L.hull);gl.uniform4f(u('row'),...L.row)},
bake:COMMON+`
float rail(float u){return -hull.y/k*(1.+.62*pow(abs(u),2.6)+.20*u)+.8*sin(u*9.);}float keel(float u){return -hull.y/k*1.15*pow(max(abs(u)-.50,0.)/.5,2.2);}
vec3 boat(vec2 p){float cx=scr.x+scr.z*.5,d,b=0.,bot=scr.y+scr.w;vec2 q=(p-vec2(cx,wl))/k;float u=q.x/(hull.x/k),H=hull.y/k,m=(tall>.5?.82:1.);
 d=max(max(q.y-keel(u),rail(u)-q.y),(abs(u)-1.)*70.);float body=cut(-d*k);b=body;
 // plank lines and the lit edge of the rail
 float pl=1.1*exp(-pow((q.y-rail(u)-1.1)/.9,2.));for(int i=1;i<4;i++){float f=float(i)/4.;pl+=.34*exp(-pow((q.y-mix(rail(u),keel(u),f))/.65,2.))*(.35+.65*vn(vec2(u*9.,f*20.)));}pl*=body;
 float top=scr.y-40.*k;for(int i=0;i<2;i++){float s=i==0?-1.:1.;b=max(b,cut(2.4*k-seg(p,vec2(cx+s*hull.x*.60,wl-hull.y*.95),vec2(cx+s*hull.x*.76,wl+7.*k))));}
 float mast=cut(3.3*k-abs(p.x-cx))*cut(p.y-top)*cut(wl-hull.y*.6-p.y)*max(cut(scr.y-6.*k-p.y),cut(p.y-bot-6.*k));b=max(b,mast);pl=max(pl,.35*exp(-pow((p.x-cx-1.9*k)/(.7*k),2.))*mast*(1.-body));
 b=max(b,cut(3.2*k*(1.-.45*abs(p.x-cx)/(scr.z*.6))-abs(p.y-(scr.y-11.*k)+.004*(p.x-cx)))*cut(scr.z*.56-abs(p.x-cx)));
 b=max(b,cut(2.6*k-abs(p.y-(bot+10.*k)))*cut(scr.z*.535-abs(p.x-cx)));
 vec2 mt=vec2(cx,top+6.*k);for(int i=0;i<2;i++){float s=i==0?-1.:1.;b=max(b,.9*cut(.7*k-seg(p,mt,vec2(cx+s*hull.x*.96,wl-hull.y*(1.6+.14*s)))));b=max(b,.8*cut(.55*k-seg(p,mt,vec2(cx+s*scr.z*.5,scr.y-12.*k))));b=max(b,.8*cut(.55*k-seg(p,vec2(cx+s*scr.z*.53,bot+10.*k),vec2(cx+s*hull.x*.80,wl-hull.y*1.2))));}
 // lacing between yard and cloth, uneven
 for(int i=0;i<12;i++){float x=scr.x+scr.z*(float(i)+.5+.3*(h1(vec2(i,2.))-.5))/12.;b=max(b,cut(.6*k-seg(p,vec2(x-2.5*k,scr.y-11.*k),vec2(x+2.5*k,scr.y-5.*k))));}
 // limp pennant: there is no wind
 vec2 f=(p-vec2(cx+3.*k,top+3.*k))/k;float fw=smoothstep(0.,17.,f.y);b=max(b,step(0.,f.y)*step(f.y,17.)*cut((3.2*(1.-.55*fw)-abs(f.x-1.4-1.6*sin(f.y*.33)))*k));
 // somebody in a straw hat and a loose coat sits on the rail, a line in the hand
 vec2 g=(p-vec2(cx+hull.x*.745,wl+rail(.745)*k))/k/m;d=length((g-vec2(-2.5,-39.))*vec2(1.08,.94))-5.4;vec2 hq=g-vec2(-3.,-43.5);{vec2 t=mat2(.985,.17,-.17,.985)*hq;d=min(d,max((abs(t.x)*.47-t.y-7.6)*.9,t.y-.6));}
 {float tt=clamp((-g.y-3.)/27.,0.,1.);d=min(d,length(g-vec2(mix(3.5,-1.,tt)+1.6*sin(tt*3.1),-3.-27.*tt))-mix(9.4,5.0,tt*tt));}d=min(d,seg(g,vec2(2.,-3.),vec2(-15.,-6.))-4.3);d=min(d,seg(g,vec2(-15.,-6.),vec2(-13.5,12.))-3.);d=min(d,seg(g,vec2(-13.5,12.),vec2(-19.,13.2))-2.);d=min(d,seg(g,vec2(-2.,-25.),vec2(-9.,-15.))-3.);d=min(d,seg(g,vec2(-9.,-15.),vec2(-17.,-15.5))-2.2);b=max(b,cut(-d*k*m));pl=max(pl,.5*exp(-pow((d+1.)/.8,2.))*step(g.x,-2.)*step(g.y,-8.));
 b=max(b,.7*cut(.55*k-seg(p,vec2(cx+hull.x*.745,wl+rail(.745)*k)+vec2(-17.,-15.)*k*m,vec2(cx+hull.x*.745-34.*k*m,wl-1.*k))));
 return vec3(b,cut(-box(p,scr.xy-vec2(8.,6.)*k,scr.xy+scr.zw+vec2(8.,6.)*k))*(1.-b),pl);}
void main(){vec2 p=P;if(p.y<hz){float v=(hz-p.y)/hz;vec2 q=vec2(p.x/k/430.,(v+.02)*13.);float n=fbm(q+vec2(0.,fbm(q*vec2(.7,.4))*1.7));o=vec4(boat(p+vec2(0.,lift)),smoothstep(.50,.74,n)*smoothstep(.015,.10,v)*smoothstep(.80,.25,v));return;}
 vec2 w=land(p);float z=w.y,px=z*z/760./k/S,yn=(p.y-hz)/(R.y-hz),fade=smoothstep(.42,.05,px);
 float bars=fbm(w*vec2(.13,.19)+vec2(3.,1.))-.5,ph=z*8.5+fbm(w*vec2(.50,.62))*17.+fbm(w*vec2(1.7,1.1)+40.)*3.,cr=.5+.5*sin(ph);cr=1.-pow(1.-cr,1.7);float am=.45+.8*vn(w*vec2(.4,.5)+7.);
 // near the row of posts the sand is even, so the tide mark is true there
 float rx=mix(row.x,row.z,yn/row.w),even=smoothstep(.02,.24,abs(p.x-rx)/R.x+.02);
 float h=slope(yn)+bars*.95*mix(.12,1.,even)+((cr-.5)*.15*am+(fbm(w*7.)-.5)*.035)*fade;
 float dr=abs(w.x+.7+.62*z-1.1*sin(z*.62+.5)-.35*sin(z*1.9)),cw=.26+.05*z+.25*vn(vec2(z*1.7,5.));h=mix(h,-.64+.05*fbm(w*3.),smoothstep(cw+.45,cw-.12,dr)*smoothstep(1.9,2.8,z));
 // her footprints: hollows in the sand, so the water finds them by itself
 float dent=0.,lip=0.;for(int i=0;i<30;i++){float f=float(i)/29.,zz=mix(1.75,30.,pow(f,1.3)),s=640./zz*k;vec2 c=vec2(mix(R.x*mix(.47,.40,tall),scr.x+scr.z*.5+hull.x*.70,pow(f,.6))+(mod(float(i),2.)*2.-1.)*.13*s+s*.4*sin(f*9.),760./zz*k+hz),e=(p-c)/vec2(.080*s,.24*s/zz+.9*k);float r=dot(e,e);if(r<6.){dent=max(dent,exp(-r*r*.8));lip=max(lip,exp(-pow(length(e-vec2(0.,1.2)),2.)*5.));}}
 h-=.10*dent;float face=cos(ph)*fade*am,H=clamp((h+1.4)/2.8,0.,1.)*255.,li=.05+.55*pow(max(face,0.),1.6)+.5*lip*(1.-dent);li*=1.-.8*dent;
 float grain=mix(1.,.80+.40*vn(w*vec2(210.,120.)),smoothstep(.016,.003,px));o=vec4(floor(H)/255.,fract(H),li,(.60+.80*fbm(w*vec2(5.,3.)))*(.35+.85*mix(.55,cr,fade))*grain*.55);}`,
main:COMMON+`uniform float V;
float hueMax;vec3 hue;
vec3 sky(vec2 p,float cl){float v=clamp((hz-p.y)/hz,0.,1.),a=X,sx=R.x*mix(.70,.5,tall),x=(p.x-sx)/R.x*mix(1.,.6,tall),side=exp(-x*x*3.6);
 vec3 zen=mix(vec3(.0045,.0085,.020),vec3(.030,.052,.092),a),mid=mix(vec3(.020,.031,.062),vec3(.135,.150,.205),a),low=mix(vec3(.56,.26,.13),vec3(1.02,.70,.48),a);
 zen=mix(zen,vec3(.30,.40,.52)*(.80+.25*a),L);mid=mix(mid,vec3(.52,.59,.66)*(.82+.22*a),L);low=mix(low,vec3(.50,.42,.32)*(.7+.5*a),L);zen*=mix(vec3(1.),hue,.35);mid*=mix(vec3(1.),hue,.35);low*=mix(vec3(1.),hue,.22);
 float band=mix(.055,.13,a);vec3 c=mix(zen,mid,smoothstep(.75,.10,v))+low*(.22+.78*side)*exp(-v/band)*mix(.8,1.,a)+low*vec3(.75,.55,.70)*.16*side*exp(-v/.30);
 return mix(c,mix(mid*.40,low*.70+mid*.3,exp(-v*9.)*(.25+.75*side)),cl*.72);}
float far(vec2 p){float x=p.x/k,t=vn(vec2(x*.0052,2.))*7.+2.*vn(vec2(x*.045,7.));return cut(p.y-(hz-t*k*smoothstep(.98,.6,p.x/R.x)*smoothstep(-.1,.25,p.x/R.x)));}
vec4 bak(vec2 p){return texture(bk,vec2(p.x,R.y-p.y)/R);}
void main(){vec2 p=P,b0=p;hue=C2/(max(max(C2.r,C2.g),C2.b)+.04);hue=mix(vec3(1.),hue,smoothstep(.002,.05,max(max(C2.r,C2.g),C2.b)));
 // when she floats the eye floats with her: land and water sway, the sail does not
 float fl=smoothstep(.95,1.,X);{float cx=scr.x+scr.z*.5;p.y+=fl*k*(2.2*sin(T*.62)+(p.x-cx)/R.x*5.*sin(T*.43+1.));}
 vec3 dark=mix(vec3(.0022,.0028,.0042),vec3(.026,.036,.050),L),lamp=mix(C1,C2,.6)*1.3+C3*.12+.02,cloth=(mix(vec3(.13,.095,.075),vec3(.62,.47,.35),max(X,L*.8))+C3*.05)*(.82+.22*vn(p/k*vec2(.5,.03))),c,glow=sky(vec2(p.x,hz-14.*k),0.),up=sky(vec2(p.x,hz*.42),0.),ridge=sky(vec2(p.x,hz-34.*k),0.)*mix(.20,.45,L)+dark;
 vec2 n=vec2(0.);float amp=0.,fresh=0.;
 if(p.y<hz){c=mix(sky(p,bak(p+vec2(T*.02*k,0.)).a),ridge,far(p));}
 else{float ry=(R.y-p.y)*S-.5,rk=fract(ry+1e-3);ivec2 ri=ivec2(p.x*S,floor(ry+1e-3));vec4 g=texelFetch(bk,ri,0),g2=texelFetch(bk,ri+ivec2(0,1),0);if((float(ri.y)+1.5)/S>R.y-hz)g2=g;float hr=mix(g.r*255.+g.g,g2.r*255.+g2.g,rk);g=mix(g,g2,rk);vec2 w=land(p);float y=(p.y-hz)/k+.35,z=w.y,yn=(p.y-hz)/(R.y-hz),px=z*z/760./k/S,h=hr/255.*2.8-1.4,d=level()-h,fd=max(fwidth(d)*.9,.003),wet=max(smoothstep(-fd,fd,d),smoothstep(.045,.015,yn)*smoothstep(.0,.03,X)),damp=smoothstep(-.20,-.01,d);
  float away2=smoothstep(.01,.05,px);vec3 al=mix(vec3(.315,.285,.255),vec3(.70,.615,.51),L)*mix(g.a,.24+.52*g.a,L)/.55;
  c=al*(mix(up*1.5,vec3(dot(up,vec3(.3,.6,.1)))*vec3(1.15,1.05,.92),L)+mix(glow,vec3(dot(glow,vec3(.3,.6,.1))),.45)*mix(g.b,.25+.5*g.b,L))*mix(1.,.50,damp);
  c+=mix(up,glow,exp(-y*.012))*damp*(.05+.10*g.b+1.2*pow(g.b,4.)*(1.-away2)*smoothstep(.35,.75,vn(w*vec2(9.,26.))));
  // the picture lights the flat, the hull shades it
  float sx=(p.x-scr.x-scr.z*.5);c+=lamp*al*1.0*exp(-1.5*(pow(sx/(scr.z*.85),2.)+pow((p.y-wl)/(120.*k),2.)))*(1.-.6*max(X,L));
  c*=1.-.72*exp(-pow(abs(sx/hull.x),6.))*smoothstep(-4.*k,5.*k,p.y-wl)*smoothstep(34.*k,0.,p.y-wl);
  // water: slow swell plus a finer ripple that dies before it gets smaller than a pixel, still at the hull, livelier towards us
  float fine=smoothstep(.10,.015,px);float away=smoothstep(.05,.22,px);vec2 sc=vec2(p.x/k*.016,y*.30);n=mix(vec2(vn(vec2(w.x*1.4,z*3.2+T*.32))-.5,vn(vec2(w.x*.8+9.,z*2.6-T*.25))-.5),vec2(vn(sc+vec2(0.,-T*.30))-.5,vn(sc*vec2(.7,.8)+vec2(9.,-T*.24))-.5),away)+.40*fine*vec2(vn(vec2(w.x*3.,z*10.-T*.6))-.5,vn(vec2(w.x*2.5+3.,z*9.+T*.5))-.5);
  float below=max(p.y-wl,0.)/k;amp=(.5+min(below*.055,15.))*k*mix(.35,1.,smoothstep(0.,.25,d));
  vec2 r=vec2(p.x+n.x*amp*1.1,2.*wl-p.y+n.y*amp*2.4),rs=vec2(r.x,min(2.*hz-p.y+n.y*amp*2.4,hz-1.));vec3 q=mix(sky(rs,bak(rs).a),ridge,far(rs));
  if(p.y>wl-1.){vec4 b=bak(r-vec2(0.,lift));vec2 uv=(r-scr.xy)/scr.zw,e=smoothstep(vec2(-.004),vec2(.004),uv)*smoothstep(vec2(1.004),vec2(.996),uv);b.rgb*=step(r.y-lift,hz-2.)*step(0.,r.y-lift);q=mix(q,cloth,b.g);
   vec3 cv=covAt(uv,1.6+y*.008);if(V>.5){float a=vn(vec2(uv.x*4.+n.x*.6,uv.y*1.3+T*.05)),a2=vn(vec2(uv.x*7.+30.,uv.y*1.8-T*.04));cv=mix(mix(C1,C2,smoothstep(.25,.75,a)),C3,smoothstep(.45,.9,a2)*.75);}
   q=mix(q,cv,e.x*e.y*.97);q=mix(q,dark*1.6,b.r);}
  // far off water is a mirror, at our feet we look into it
  float fr=mix(1.,.10,pow(smoothstep(.28,1.,yn),1.15));vec3 bed=mix(mix(vec3(.0030,.0060,.0085),vec3(.012,.020,.028),X)*mix(vec3(1.),hue,.4),al*.52*vec3(.72,.95,1.)+.06,L);c=mix(c,mix(bed,q,mix(fr,max(fr,.30),L)),wet);
  c+=glow*mix(.30,.12,L)*exp(-pow((d-.3*fd)/(fd*1.3+.004),2.))*smoothstep(1.,.05,yn)*smoothstep(.01,.05,yn);fresh=wet;c=mix(ridge,c,clamp((p.y-hz)*S,0.,1.));}
 // the posts: nine of them, each one ninth of the song
 for(int i=0;i<9;i++){float f=(float(i)+1.)/9.,yn=mix(.012,row.w,f),gy=hz+(R.y-hz)*yn,s=(gy-hz)*640./760.,gx=mix(row.x,row.z,yn/row.w);if(abs(p.x-gx)>s*.35+8.||(tall>.5&&(i&1)==1))continue;
  float ht=(.74+.34*h1(vec2(i,4.)))*s,wd=max(.034*s,.8),ln=(h1(vec2(i,8.))-.5)*(i==6?.30:.10),t=(gy-p.y)/ht;
  float bump=1.+.16*(vn(vec2(p.y/s*7.,float(i)*3.))-.5)+.10*(vn(vec2(p.y/s*31.,float(i)))-.5);float dx=p.x-gx-(gy-p.y)*ln,st=cut(wd*bump*(1.-.12*t)-abs(dx))*cut(p.y-gy+ht+dx*.5)*cut(gy-p.y);
  float gone=smoothstep(f-.012,f+.004,X),rf=cut(wd*(1.+.3*n.y)-abs(p.x-gx-(p.y-gy)*ln+n.x*(p.y-gy)*.10))*cut(p.y-gy)*cut(gy+ht*.97-p.y)*gone*fresh;
  vec3 wood=dark*1.5+up*.05+lamp*.03*smoothstep(0.,-wd,dx);wood=mix(wood,wood*.45+glow*.05,smoothstep(.30,.24,t));c=mix(c,wood,st);c=mix(c,dark*1.5+up*.06,rf*mix(.80,.30,smoothstep(.3,1.,(p.y-hz)/(R.y-hz))));}
 // anchor rope: lies on the sand, comes tight when she lifts
 {vec2 A=vec2(scr.x+scr.z*.5-hull.x*.97,wl-hull.y*1.52),B=vec2(max(A.x-104.*k,10.*k),wl+58.*k);float t=clamp((A.x-p.x)/(A.x-B.x),0.,1.),sl=1.-smoothstep(.55,.97,X),e=1.+3.2*sl,yy=mix(B.y,A.y,pow(1.-t,e)),sg=(A.y-B.y)*e*pow(max(1.-t,1e-3),e-1.)/(A.x-B.x);c=mix(c,dark*2.,step(B.x,p.x)*step(p.x,A.x)*cut(.8*k-abs(p.y-yy)/sqrt(1.+sg*sg)));float rg=length((p-B)*vec2(.32,1.));c+=glow*.25*exp(-pow((rg-3.*k)/(.8*k),2.))*smoothstep(.2,.3,X);}
 if(b0.y<wl+9.*k){vec4 b=bak(b0-vec2(0.,lift));b.rgb*=step(0.,b0.y-lift)*step(b0.y-lift,hz-1.);c=mix(c,cloth,b.g);c=mix(c,dark+b.b*(glow*mix(.14,.10,L)+lamp*.12),b.r);}
 c=tone(c*1.35);c=out3(c);c+=(h1(gl_FragCoord.xy)-.5)/200.;o=vec4(c,1.);}`};
// the window's height is not kept in L by every caller, so keep it here
const innerH=L=>L.H;const p0=SC.sail.plot;SC.sail.plot=(w,h,o)=>Object.assign(p0(w,h,o),{H:h,W:w})}
export default SC.sail
