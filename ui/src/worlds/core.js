// What the drawn worlds share on the graphics side: one full-window triangle, a few textures, no work left behind.
export const VS = `#version 300 es
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0,1);}`
/** R is the window in CSS pixels, S the drawn pixels per CSS pixel, P the point in CSS pixels from the top left. */
export const HD = `#version 300 es
precision highp float;precision highp int;out vec4 o;uniform vec2 R;uniform float S;
#define P vec2(gl_FragCoord.x/S,R.y-gl_FragCoord.y/S)
float h1(vec2 p){uvec2 q=floatBitsToUint(p+vec2(.5,1.5));uint h=q.x*1597334673u^q.y*3812015801u;h^=h>>15;h*=2246822519u;h^=h>>13;h*=3266489917u;h^=h>>16;return float(h)*(1./4294967295.);}
float vn(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(h1(i),h1(i+vec2(1,0)),f.x),mix(h1(i+vec2(0,1)),h1(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){p=mat2(.8,.6,-.6,.8)*p+17.37;float a=.5,s=0.;for(int i=0;i<5;i++){s+=a*vn(p);p=mat2(1.6,1.2,-1.2,1.6)*p;a*=.5;}return s;}
vec3 lin(vec3 c){return pow(c,vec3(2.2));}
vec3 out3(vec3 c){return mix(c*12.92,1.055*pow(max(c,vec3(0.)),vec3(1./2.4))-.055,step(.0031308,c));}
`
/** A canvas with programs and textures. Programs compile beside the page, so nothing waits for them; `build` runs again after a lost context. */
export function glass(cv, build, wake, most = 2.6e6) {
  const gl = cv.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, powerPreference: 'low-power' }); if (!gl) return null
  const g = { gl, w: 0, h: 0, s: 1, ready: false, dead: false, fresh: true, born: 0 }; let list = [], par, poll = 0
  g.program = (vs, fs, names) => {
    const mk = (t, src) => { const x = gl.createShader(t); gl.shaderSource(x, src); gl.compileShader(x); return x }, p = gl.createProgram(), a = mk(gl.VERTEX_SHADER, vs), b = mk(gl.FRAGMENT_SHADER, fs); gl.attachShader(p, a); gl.attachShader(p, b); gl.linkProgram(p)
    const o = { p, u: {}, end() { if (!gl.getProgramParameter(p, gl.LINK_STATUS)) { if (gl.isContextLost()) return; throw Error((gl.getShaderInfoLog(a) || '') + (gl.getShaderInfoLog(b) || '') + (gl.getProgramInfoLog(p) || '')) } for (const n of names) o.u[n] = gl.getUniformLocation(p, n); gl.deleteShader(a); gl.deleteShader(b) } }
    list.push(o); return o
  }
  /** A texture on its own unit. `put` takes a picture or canvas, `data` raw bytes. */
  g.texture = (unit, { mip = false, near = false, repeat = false } = {}) => {
    const x = gl.createTexture(), T = gl.TEXTURE_2D, on = () => { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(T, x) }; on(); const m = near ? gl.NEAREST : gl.LINEAR
    gl.texParameteri(T, gl.TEXTURE_MIN_FILTER, mip ? gl.LINEAR_MIPMAP_LINEAR : m); gl.texParameteri(T, gl.TEXTURE_MAG_FILTER, m); gl.texParameteri(T, gl.TEXTURE_WRAP_S, repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE); gl.texParameteri(T, gl.TEXTURE_WRAP_T, repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE); gl.texImage2D(T, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 255]))
    return { x, unit, on, put(src) { on(); gl.texImage2D(T, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src); if (mip) gl.generateMipmap(T) }, data(w, h, d) { on(); gl.texImage2D(T, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, d); if (mip) gl.generateMipmap(T) } }
  }
  /** Something drawn once and kept: the caller's draw calls go into texture `t`, with four samples per pixel when asked. */
  g.bake = (t, w, h, draw, smooth = true) => {
    const T = gl.TEXTURE_2D, F = gl.FRAMEBUFFER, a = gl.createFramebuffer(), b = smooth && gl.createFramebuffer(), rb = smooth && gl.createRenderbuffer(); t.on(); gl.texImage2D(T, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    gl.bindFramebuffer(F, a); gl.framebufferTexture2D(F, gl.COLOR_ATTACHMENT0, T, t.x, 0); if (smooth) { gl.bindRenderbuffer(gl.RENDERBUFFER, rb); gl.renderbufferStorageMultisample(gl.RENDERBUFFER, 4, gl.RGBA8, w, h); gl.bindFramebuffer(F, b); gl.framebufferRenderbuffer(F, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, rb) }
    gl.viewport(0, 0, w, h); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); draw()
    if (smooth) { gl.bindFramebuffer(gl.READ_FRAMEBUFFER, b); gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, a); gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST); gl.deleteRenderbuffer(rb); gl.deleteFramebuffer(b) } gl.bindFramebuffer(F, null); gl.deleteFramebuffer(a); gl.viewport(0, 0, cv.width, cv.height)
  }
  g.size = (w, h) => { g.w = w; g.h = h; g.s = Math.min(devicePixelRatio || 1, Math.sqrt(most / Math.max(1, w * h))); const W = Math.max(1, Math.round(w * g.s)), H = Math.max(1, Math.round(h * g.s)); if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; gl.viewport(0, 0, W, H); g.fresh = true } }
  /** 0 until the first frame can be drawn, then up to 1, so whatever stands in meanwhile can hand over. */
  g.age = now => g.ready || g.born ? clamp((now - g.born) / 260) : 0
  g.frame = pr => { gl.useProgram(pr.p); gl.uniform2f(pr.u.R, g.w, g.h); gl.uniform1f(pr.u.S, g.s) }
  g.draw = () => gl.drawArrays(gl.TRIANGLES, 0, 3)
  const look = () => { poll = 0; if (g.dead || gl.isContextLost()) return; if (par && !list.every(o => gl.getProgramParameter(o.p, par.COMPLETION_STATUS_KHR))) { poll = setTimeout(look, 8); return } try { list.forEach(o => o.end()); done?.(g) } catch (e) { console.error(e); return } g.ready = g.fresh = true; g.born ||= performance.now(); wake() }
  let done; const start = () => { list = []; g.ready = false; par = gl.getExtension('KHR_parallel_shader_compile'); gl.bindVertexArray(gl.createVertexArray()); gl.disable(gl.DITHER); done = build(g); poll = setTimeout(look, 0) }
  const lost = e => { e.preventDefault(); g.ready = false }; cv.addEventListener('webglcontextlost', lost); cv.addEventListener('webglcontextrestored', start); start()
  g.destroy = () => { g.dead = true; g.ready = false; clearTimeout(poll); cv.removeEventListener('webglcontextlost', lost); cv.removeEventListener('webglcontextrestored', start); setTimeout(() => gl.getExtension('WEBGL_lose_context')?.loseContext(), 700) } // giving the card's memory back can take a moment: not while something moves
  return g
}
/** OKLab to linear light, written into `out` at `i`. */
export function light(c, out, i) { const l = (c[0] + .3963377774 * c[1] + .2158037573 * c[2]) ** 3, m = (c[0] - .1055613458 * c[1] - .0638541728 * c[2]) ** 3, s = (c[0] - .0894841775 * c[1] - 1.291485548 * c[2]) ** 3; out[i] = Math.max(0, 4.0767416621 * l - 3.3077115913 * m + .2309699292 * s); out[i + 1] = Math.max(0, -1.2684380046 * l + 2.6097574011 * m - .3413193965 * s); out[i + 2] = Math.max(0, -.0041960863 * l - .7034186147 * m + 1.707614701 * s) }
export const clamp = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x))
export const mix = (a, b, k) => a + (b - a) * k
export const ease = x => { x = clamp(x); return x * x * (3 - 2 * x) }
