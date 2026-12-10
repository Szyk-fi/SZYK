#!/usr/bin/env python3
"""Headless Linux/Mesa GL regression. Requires NumPy and EGL/OpenGL libraries.
Run: python3 tools/liquid-light/test_v32_filaments.py 256 (or 512).
No SDL, display server, or repository writes required.
"""
import os, ctypes as C, numpy as np, pathlib, json, sys
os.environ['EGL_PLATFORM']='surfaceless'
E=C.CDLL('libEGL.so.1'); G=C.CDLL('libGL.so.1')
P=C.c_void_p; I=C.c_int; U=C.c_uint; F=C.c_float
def fn(lib,n,rest,*args):
 f=getattr(lib,n); f.restype=rest; f.argtypes=list(args); return f
get=fn(E,'eglGetDisplay',P,P); init=fn(E,'eglInitialize',U,P,P,P); bind=fn(E,'eglBindAPI',U,U); choose=fn(E,'eglChooseConfig',U,P,P,P,I,P); ctx=fn(E,'eglCreateContext',P,P,P,P,P); surf=fn(E,'eglCreatePbufferSurface',P,P,P,P); current=fn(E,'eglMakeCurrent',U,P,P,P,P)
d=get(None); major=I(); minor=I(); assert init(d,C.byref(major),C.byref(minor)); assert bind(0x30A2)
attrs=(I*9)(0x3033,1,0x3040,8,0x3024,8,0x3023,8,0x3038); cfg=P(); count=I(); assert choose(d,attrs,C.byref(cfg),1,C.byref(count)) and count.value
context=ctx(d,cfg,None,(I*7)(0x3098,3,0x30FB,3,0x30FD,1,0x3038)); assert context
surface=surf(d,cfg,(I*5)(0x3057,1,0x3056,1,0x3038)); assert surface and current(d,surface,surface,context)
def gl(n,rest,*args):return fn(G,'gl'+n,rest,*args)
print(gl('GetString',C.c_char_p,U)(0x1F01).decode(),gl('GetString',C.c_char_p,U)(0x1F02).decode())
create=gl('CreateShader',U,U); source=gl('ShaderSource',None,U,I,P,P); compile=gl('CompileShader',None,U); getshader=gl('GetShaderiv',None,U,U,P); log=gl('GetShaderInfoLog',None,U,I,P,P)
def shader(kind,src):
 s=create(kind); p=C.c_char_p(src.encode());source(s,1,C.byref(p),None);compile(s); ok=I();getshader(s,0x8B81,C.byref(ok));b=C.create_string_buffer(8192);log(s,len(b),None,b);assert ok.value,b.value.decode();return s
v=shader(0x8B31,'#version 330 core\nout vec2 uv;void main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.-1.,0.,1.);}')
f=shader(0x8B30,pathlib.Path(__file__).with_name('extension.frag').read_text()); prog=gl('CreateProgram',U)(); attach=gl('AttachShader',None,U,U);attach(prog,v);attach(prog,f);gl('LinkProgram',None,U)(prog);ok=I();gl('GetProgramiv',None,U,U,P)(prog,0x8B82,C.byref(ok));assert ok.value
use=gl('UseProgram',None,U); use(prog); loc=gl('GetUniformLocation',I,U,C.c_char_p); uni=gl('Uniform1i',None,I,I); unif=gl('Uniform1f',None,I,F)
for i,name in enumerate(['phaseIn','oilIn','waterIn','filmIn']):uni(loc(prog,name.encode()),i)
vao=U();gl('GenVertexArrays',None,I,P)(1,C.byref(vao));gl('BindVertexArray',None,U)(vao)
texs=(U*8)();gl('GenTextures',None,I,P)(8,texs);fbs=(U*2)();gl('GenFramebuffers',None,I,P)(2,fbs)
active=gl('ActiveTexture',None,U);bt=gl('BindTexture',None,U,U);image=gl('TexImage2D',None,U,I,I,I,I,I,U,U,P);param=gl('TexParameteri',None,U,U,I);bf=gl('BindFramebuffer',None,U,U);att=gl('FramebufferTexture2D',None,U,U,U,U,I);drawbuf=gl('DrawBuffers',None,I,P);readbuf=gl('ReadBuffer',None,U);read=gl('ReadPixels',None,I,I,I,I,U,U,P); draw=gl('DrawArrays',None,U,I,I);viewport=gl('Viewport',None,I,I,I,I);err=gl('GetError',U)
N=int(sys.argv[1]) if len(sys.argv)>1 else 256
assert N in (256,512), 'Use 256 or 512 for the regression.'
for j in range(2):
 bf(0x8D40,fbs[j])
 for k in range(4):
  bt(0x0DE1,texs[j*4+k]);image(0x0DE1,0,0x8814,N,N,0,0x1908,0x1406,None);param(0x0DE1,0x2801,0x2600);param(0x0DE1,0x2800,0x2600);att(0x8D40,0x8CE0+k,0x0DE1,texs[j*4+k],0)
 drawbuf(4,(U*4)(*[0x8CE0+k for k in range(4)]));assert gl('CheckFramebufferStatus',U,U)(0x8D40)==0x8CD5
viewport(0,0,N,N)
def run(state,strength,steps,angle=0.,detail=0.):
 active(0x84C0)
 for k,a in enumerate(state):
  a=np.ascontiguousarray(a,np.float32);bt(0x0DE1,texs[k]);image(0x0DE1,0,0x8814,N,N,0,0x1908,0x1406,a.ctypes.data)
 front=0;unif(loc(prog,b'detailTransport'),detail);unif(loc(prog,b'extension'),strength);unif(loc(prog,b'stretchAngle'),angle);unif(loc(prog,b'stretchRadius'),.25);gl('Uniform2f',None,I,F,F)(loc(prog,b'stretchCenter'),.5,.5)
 sub=max(1,(N+255)//256)
 unif(loc(prog,b'stepScale'),N/(256*sub))
 for step in range(steps):
  for _ in range(sub):
   bf(0x8D40,fbs[1-front])
   for k in range(4):active(0x84C0+k);bt(0x0DE1,texs[front*4+k])
   draw(4,0,3);front=1-front
 bf(0x8D40,fbs[front]);out=[]
 for k in range(4):
  a=np.empty((N,N,4),np.float32);readbuf(0x8CE0+k);read(0,0,N,N,0x1908,0x1406,a.ctypes.data);out.append(a)
 assert err()==0;return out
def validate(s,t):
 vol=t[0].sum(2)
 drift=max(float(np.max(np.abs(b.sum((0,1),dtype=np.float64)-a.sum((0,1),dtype=np.float64))/np.maximum(np.abs(a.sum((0,1),dtype=np.float64)),1))) for a,b in zip(s[:3],t[:3]))
 minimum=min(float(z.min()) for z in t[:3])
 assert all(np.isfinite(z).all() for z in t)
 assert drift<3e-6 and minimum>=-1e-6 and vol.min()>=.64998 and vol.max()<=1.35002
 return dict(mass_drift=drift,minimum=minimum,volume_min=float(vol.min()),volume_max=float(vol.max()))
Y,X=np.mgrid[:N,:N]; x=(X+.5)/N-.5;y=(Y+.5)/N-.5
a=(1/(1+np.exp(np.clip((np.hypot(x,y)-.27)/.005,-60,60)))).astype(np.float32)
p=np.zeros((N,N,4),np.float32);p[:,:,0]=a;p[:,:,1]=1-a
stripe=.5+.5*np.sin(2*np.pi*(y*27+1.6*np.sin(x*11)))
o=np.zeros_like(p);w=np.zeros_like(p);film=np.ones_like(p)
o[:,:,:3]=p[:,:,:1]*np.stack([.2+3.8*stripe,.3+1.4*(1-stripe),.4+.9*stripe],2);o[:,:,3]=a*.3
w[:,:,:3]=p[:,:,1:2]*np.array([3.,1.,.4]);w[:,:,3]=p[:,:,1]*.3
film[:,:,0]=.6+1.1*a;film[:,:,1]=1.2-.5*a;film[:,:,2]=.2*a;film[:,:,3]=.25+.5*a
s=[p,o,w,film];outs=[];results=[]
for detail in (0.,1.):
 t=run(s,1.,240,detail=detail);outs.append(t)
 res=validate(s,t);vol=t[0].sum(2)
 oc=t[1][:,:,0]/np.maximum(t[0][:,:,0],1e-8);mask=(t[0][:,:,0]/vol>.99)&(abs(x)<.14)&(abs(y)<.10)
 res.update(detail=detail,contrast=float(oc[mask].std()),p05=float(np.percentile(oc[mask],5)),p95=float(np.percentile(oc[mask],95)))
 assert np.max(t[1][:,:,:3]-4.0001*t[0][:,:,:1])<1e-5
 assert np.max(t[2][:,:,:3]-3.0001*t[0][:,:,1:2])<1e-5
 assert np.array_equal(t[0],outs[0][0]) and np.array_equal(t[3],outs[0][3])
 results.append(res)
assert results[1]['contrast']>1.3*results[0]['contrast']
rng=np.random.default_rng(42);p=rng.uniform(.001,1,(N,N,4));p/=p.sum(2,keepdims=True)
p[:N//2,:N//2]=[1,0,0,0];p[N//2:,N//2:]=[0,1,0,0];p*=rng.uniform(.65,1.35,(N,N,1));p=p.astype(np.float32)
o=np.ascontiguousarray(p[:,:,:1]*rng.uniform(0,12,(N,N,4)),np.float32);w=np.ascontiguousarray(p[:,:,1:2]*rng.uniform(0,12,(N,N,4)),np.float32);o[:,:,3]*=1/12;w[:,:,3]*=1/12
film=np.broadcast_to(np.array([1.2,.7,-.3,.5],np.float32),(N,N,4)).copy();s=[p,o,w,film]
t=run(s,0.,5,detail=1.);assert all(np.array_equal(a,b) for a,b in zip(s,t))
a=run(s,.7,120,.7,detail=0.);t=run(s,.7,120,.7,detail=1.);assert np.array_equal(a[0],t[0]) and np.array_equal(a[3],t[3]) and np.array_equal(t[3],film)
stress=validate(s,t)
assert np.max(t[1][:,:,:3]-12*t[0][:,:,:1])<1e-5 and np.max(t[2][:,:,:3]-12*t[0][:,:,1:2])<1e-5
print(json.dumps(dict(grid=N,filaments=results,stress=stress),indent=2))
