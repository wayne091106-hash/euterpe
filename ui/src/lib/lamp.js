// The light inside the frame: the played part is lit, its edge is the place in the song, folds trail behind it.
// Worked out for every pixel, so the edge has no steps, the glow has no borders and the gradients do not band.
const NAMES = ['--l0', '--l1', '--l2', '--d0', '--d1']; let probe
/** The five colours of the current cover, as sRGB 0..1. Any CSS colour is understood. */
export function colours() {
  probe ??= new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true }); const st = getComputedStyle(document.documentElement)
  return NAMES.map(n => { probe.clearRect(0, 0, 1, 1); probe.fillStyle = '#888'; probe.fillStyle = st.getPropertyValue(n).trim(); probe.fillRect(0, 0, 1, 1); const d = probe.getImageData(0, 0, 1, 1).data; return [d[0] / 255, d[1] / 255, d[2] / 255] })
}
const VS = `#version 300 es
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0,1);}`
const FS = `#version 300 es
precision highp float;precision highp int;out vec4 o;uniform vec2 R;uniform float S,P,T,A,K;uniform vec3 C[5];uniform vec2 Q[4];
float h1(vec2 p){uvec2 q=uvec2(p);uint h=q.x*1597334673u^q.y*3812015801u;h^=h>>15;h*=2246822519u;h^=h>>13;return float(h)*(1./4294967295.);}
vec3 li(vec3 c){return pow(c,vec3(2.2));}
float curve(float y,float t){return sin(y*3.1+.5+t*.55)+.38*sin(y*5.9+2.1-t*.41);}
void main(){vec2 p=vec2(gl_FragCoord.x/S,R.y-gl_FragCoord.y/S);float y=p.y/R.y,hold=clamp(P*R.x/24.,0.,1.)*clamp((1.-P)*R.x/12.,0.,1.),d=P*R.x+A*hold*curve(y,T)-p.x;
 float n=max(-d,0.),b=max(d,0.);vec3 dark=mix(li(C[3]),li(C[4]),smoothstep(0.,R.x*.6,n+y*R.y*.5)),glow=li(mix(C[1],C[2],.6));
 dark+=glow*(.17*exp(-n/9.)+.10*exp(-n/38.)+.035*exp(-n/110.))*smoothstep(0.,.01,P);
 float far=smoothstep(0.,max(R.x*.62,1.),b);vec3 lit=mix(li(C[2]),mix(li(C[1]),mix(li(C[2]),li(C[0]),.25)*.8,smoothstep(.4,1.,far)),smoothstep(0.,.5,far));{float l=dot(lit,vec3(.21,.72,.07));lit=max(mix(vec3(l),lit,1.+.35*(1.-K)),0.);}lit=mix(li(C[4]),lit,K);
 // Each fold is a soft turn of the same sheet: bright where it faces the edge, falling away behind.
 float s=0.,g=0.;for(int i=0;i<7;i++){float f=float(i)+1.,off=R.x*(.016*f+.0082*f*f),z=d-off+A*(.9+.16*f)*(curve(y,T*(1.-f*.05)+f*1.7)-curve(y,T)*.4)*hold,w=8.+off*.34,q=exp(-f*.24)*smoothstep(0.,30.,P*R.x-off);s+=smoothstep(-.6,1.6+f*.35,z)*exp(-max(z,0.)/w)*q;g+=exp(-pow((z-.6)/(1.0+f*.16),2.))*q*(.55+.45*sin(y*3.+f*2.3));}
 lit*=1.+s*.34-.10*smoothstep(0.,1.4,s);lit+=glow*(g*.085+.20*exp(-b/7.)+.10*exp(-b/26.));
 vec3 c=mix(dark,lit,smoothstep(-.5/S,.5/S,d)*step(.0005,P));float on=smoothstep(0.,.004,P);for(int i=0;i<4;i++)on*=1.-.78*smoothstep(-7.,3.,min(p.x-Q[i].x,Q[i].y-p.x));c+=(glow*.55+.45)*on*(exp(-d*d/.72)*.95+exp(-abs(d)/2.6)*.26);
 c=pow(clamp(c,0.,1.),vec3(1./2.2))+(h1(gl_FragCoord.xy)+h1(gl_FragCoord.yx+71.)-1.)/255.;o=vec4(c,1.);}`
/** `draw(w, h, position 0..1, seconds, colours, bend in px, strength of the light, stretches [from, to] where words stand and the edge is faint)` */
export function lamp(cv) {
  const gl = cv.getContext('webgl2', { alpha: false, antialias: false, depth: false, stencil: false, powerPreference: 'low-power' }); if (!gl) return null; let u
  const init = () => { const pr = gl.createProgram(); for (const [t, s] of [[gl.VERTEX_SHADER, VS], [gl.FRAGMENT_SHADER, FS]]) { const x = gl.createShader(t); gl.shaderSource(x, s); gl.compileShader(x); if (!gl.getShaderParameter(x, gl.COMPILE_STATUS) && !gl.isContextLost()) throw Error(gl.getShaderInfoLog(x)); gl.attachShader(pr, x) } gl.linkProgram(pr); gl.useProgram(pr); gl.bindVertexArray(gl.createVertexArray()); u = Object.fromEntries(['R', 'S', 'P', 'T', 'A', 'K', 'C', 'Q'].map(n => [n, gl.getUniformLocation(pr, n)])) }
  init(); const lost = e => e.preventDefault(); cv.addEventListener('webglcontextlost', lost); cv.addEventListener('webglcontextrestored', init); const C = new Float32Array(15), Q = new Float32Array(8)
  return {
    draw(w, h, p, t, cols, a = 4, k = 1, quiet = []) { if (gl.isContextLost() || !w || !h) return; const d = Math.min(2, devicePixelRatio || 1), W = Math.round(w * d), H = Math.round(h * d); if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; gl.viewport(0, 0, W, H) } cols.forEach((c, i) => C.set(c, i * 3)); gl.uniform2f(u.R, w, h); gl.uniform1f(u.S, d); gl.uniform1f(u.P, p); gl.uniform1f(u.T, t % 3600); gl.uniform1f(u.A, a); gl.uniform1f(u.K, k); gl.uniform3fv(u.C, C); for (let i = 0; i < 4; i++) { Q[i * 2] = quiet[i]?.[0] ?? -99; Q[i * 2 + 1] = quiet[i]?.[1] ?? -99 } gl.uniform2fv(u.Q, Q); gl.drawArrays(gl.TRIANGLES, 0, 3) },
    destroy() { cv.removeEventListener('webglcontextrestored', init); gl.getExtension('WEBGL_lose_context')?.loseContext() },
  }
}
