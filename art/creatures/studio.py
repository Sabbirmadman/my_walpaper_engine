import bpy as b,numpy as np, os,json,struct,sys
from math import *
from mathutils import Vector as V
b.ops.wm.read_factory_settings(use_empty=True)
for d in ['source','pictures','export']:os.makedirs(d,exist_ok=True)
S=b.context.scene
S.render.fps=24
rng=np.random.default_rng(817)
verts=[];faces=[];uv=[];ids=[];weights=[];materials=[]
bones={}
def bone(n,p,parent='body'):
 bones[n]=(p,parent)
 return n
bone('body',(0,0,0),None)
def mix(a,c,t):return np.array(a)+(np.array(c)-a)*np.asarray(t)[...,None]
def sat(x):return np.clip(x,0,1)
def noise(n):
 y,x=np.indices((N,N))*n/N
 a=rng.standard_normal((n,n))
 i=x.astype(int);j=y.astype(int);f=x-i;g=y-j
 return (1-g)*((1-f)*a[j,i]+f*a[j,(i+1)%n])+g*((1-f)*a[(j+1)%n,i]+f*a[(j+1)%n,(i+1)%n])
N=512
v,u=(np.indices((N,N))+.5)/N
a=u*tau
sn=np.sin;cs=np.cos
cloud=noise(8)*.55+noise(24)*.4+noise(61)*.24
grain=noise(180)*.6+noise(512)*.4
def mat(name,c,r=.42,h=0,alpha=1,detail=1):
 m=b.data.materials.new(name);m.use_nodes=True;m.use_backface_culling=False
 tree=m.node_tree;p=tree.nodes.get('Principled BSDF')
 def tex(label,data,color=False):
  im=b.data.images.new(name+label,N,N,alpha=True)
  if not color:im.colorspace_settings.name='Non-Color'
  im.pixels.foreach_set(np.ascontiguousarray(data,dtype='f').ravel());im.pack()
  t=tree.nodes.new('ShaderNodeTexImage');t.image=im;t.location=(-800,400-320*len([i for i in tree.nodes if i.type=='TEX_IMAGE']))
  return t.outputs
 def link(x,y):tree.links.new(x,y)
 rgba=np.ones((N,N,4));rgba[:,:,:3]=sat(np.asarray(c)/255*(1+detail*(cloud*.103+grain*.065))[...,None])**1.4;rgba[:,:,3]=alpha
 t=tex(' pigment',rgba,True);link(t[0],p.inputs['Base Color'])
 def node(k,y):
  q=tree.nodes.new('ShaderNode'+k);q.location=(-430,y);return q
 if np.min(alpha)<1:
  link(t[1],p.inputs['Alpha']);m.surface_render_method='BLENDED'
 rgba[:]=1;rgba[:,:,1]=sat(r+.04*cloud+.02*grain)
 q=node('SeparateColor',-180);link(tex(' finish',rgba)[0],q.inputs[0]);link(q.outputs[1],p.inputs['Roughness'])
 dy,dx=np.gradient(h+detail*(.08*grain+.14*cloud))
 norm=np.stack([-dx,-dy,np.ones_like(dx)],2)
 rgba[:,:,:3]=.5+.5*norm/np.linalg.norm(norm,axis=2,keepdims=True)
 q=node('NormalMap',-500);link(tex(' relief',rgba)[0],q.inputs[1]);link(q.outputs[0],p.inputs['Normal'])
 materials.append(m);return len(materials)-1
def blend(l,r,f):
 f=max(0,min(1,f));return {l:1-f,r:f}
def grid(m,w,I,J,fn,wrap=False,flip=False):
 start=len(verts)
 for j in range(J+1):
  for i in range(I+1-wrap):
   x=i/I;y=j/J;pt=V(fn(x,y));verts.append(pt)
   weights.append(w(pt,x,y) if callable(w) else {w:1})
 def idx(i,j):return start+j*(I+1-wrap)+i%(I+1-wrap)
 for j in range(J):
  for i in range(I):
   f=[(i,j),(i+1,j),(i+1,j+1),(i,j+1)][::(-1 if flip else 1)]
   faces.append([idx(*k) for k in f]);ids.append(m);uv.extend([(x/I,y/J) for x,y in f])
def tube(m,w,path,n=10,axis=(1,0,0),cap=True):
 ps=[V(k[:3]) for k in path];frames=[];e=V(axis)
 for i,p in enumerate(ps):
  d=(ps[min(i+1,len(ps)-1)]-ps[max(0,i-1)]).normalized()
  if abs(e.normalized().dot(d))>.995:e=d.orthogonal()
  t=d.cross(e).normalized();e=t.cross(d)
  frames.append((e*path[i][3],t*path[i][-1]))
 def fn(x,y):
  i=round(y*(len(ps)-1));r,s=frames[i];return ps[i]+r*cos(tau*x)+s*sin(tau*x)
 start=len(verts);grid(m,w,n,len(ps)-1,fn,True)
 if cap:
  for j in [0,len(ps)-1]:
   for i in range(1,n-1):
    f=[0,i,i+1][::1 if j else -1];faces.append([start+j*n+k for k in f]);ids.append(m);uv.extend([(k/n,j/(len(ps)-1)) for k in f])
def oval(m,w,p,r,n=14,k=9,axis=(0,1,0),side=(1,0,0)):
 path=[]
 for t in np.linspace(-1.54,1.54,k+1):
  path.append((* (V(p)+V(axis).normalized()*r[1]*sin(t)),r[0]*cos(t),r[2]*cos(t)))
 tube(m,w,path,n,side)
def eye():return mat('Obsidian',[10,10,14],.118,detail=.09)
def finish(file,name,L,clips,cam,target,zoom,span=2,ground=True):
 global S
 ar=b.data.armatures.new(name);rig=b.data.objects.new(name,ar);S.collection.objects.link(rig);b.context.view_layer.objects.active=rig;rig.select_set(True)
 b.ops.object.mode_set(mode='EDIT')
 for n,(pt,parent) in bones.items():
  q=ar.edit_bones.new(n);q.head=V(pt)*L;q.tail=q.head+V((0,.055*L,0))
  if parent:q.parent=ar.edit_bones[parent]
 b.ops.object.mode_set(mode='OBJECT')
 me=b.data.meshes.new(file);me.from_pydata([x*L for x in verts],[],faces);me.update()
 for m in materials:me.materials.append(m)
 me.polygons.foreach_set('material_index',ids);me.polygons.foreach_set('use_smooth',[True]*len(ids))
 me.uv_layers.new().data.foreach_set('uv',np.array(uv,'f').ravel())
 ob=b.data.objects.new(file,me);S.collection.objects.link(ob);ob.parent=rig
 groups={n:ob.vertex_groups.new(name=n) for n in bones}
 for i,d in enumerate(weights):
  for n,f in d.items():
   if f>0:groups[n].add([i],f,'REPLACE')
 ob.modifiers.new('Skeleton','ARMATURE').object=rig
 rig.animation_data_create()
 for label,count,motion in clips:
  act=b.data.actions.new(label);act.use_fake_user=True;rig.animation_data.action=act
  for frame in range(count+1):
   for q in rig.pose.bones:
    q.rotation_mode='XYZ';q.rotation_euler=(0,0,0);q.location=(0,0,0);q.scale=(1,1,1)
   def pose(n,x=0,y=0,z=0,loc=(0,0,0),scale=(1,1,1)):
    q=rig.pose.bones[n];q.rotation_euler=(x,y,z);q.location=V(loc)*L;q.scale=scale
   motion(pose,tau*(frame%count)/count)
   for q in rig.pose.bones:
    for key in ['location','rotation_euler','scale']:q.keyframe_insert(key,frame=frame)
  rig.animation_data.action=None
 S.frame_start=0;S.frame_end=max(c[1] for c in clips)
 for q in rig.pose.bones:q.matrix_basis.identity()
 b.context.view_layer.update()
 path=os.path.abspath('export/'+file+'.glb')
 b.context.preferences.filepaths.save_version=0
 b.ops.wm.save_as_mainfile(filepath=os.path.abspath('source/'+file+'.blend'))
 b.ops.export_scene.gltf(filepath=path,export_animation_mode='ACTIONS',export_force_sampling=True,export_image_format='AUTO')
 with open(path,'rb') as f:
  f.seek(12);size=struct.unpack('<I',f.read(4))[0];f.read(4);g=json.loads(f.read(size))
 acc=g['accessors'];pr=g['meshes'][0]['primitives']
 info=dict(file=file+'.glb',name=name,length=round(max(acc[p['attributes']['POSITION']]['max'][span] for p in pr)-min(acc[p['attributes']['POSITION']]['min'][span] for p in pr),5),triangles=sum(acc[p['indices']]['count']//3 for p in pr),clips=[dict(name=c['name'],seconds=round(max(acc[s['input']]['max'][0] for s in c['samplers']),5)) for c in g['animations']])
 print(info,flush=True)
 assert len(g['skins'])==1 and info['triangles']<=10000 and sorted(c['name'] for c in info['clips'])==sorted(k[0] for k in clips)
 assert all('normalTexture' in m and 'metallicRoughnessTexture' in m['pbrMetallicRoughness'] for m in g['materials'])
 b.ops.wm.read_factory_settings(use_empty=True);b.ops.import_scene.gltf(filepath=path)
 S=b.context.scene
 for obj in list(S.objects):
  if obj.type=='ARMATURE':obj.animation_data_clear();obj.data.pose_position='REST'
 if ground:
  b.ops.mesh.primitive_plane_add(size=200,location=(0,0,-.001*L))
  m=b.data.materials.new('Slate');m.diffuse_color=(.125,.154,.15,1);b.context.object.data.materials.append(m)
 def aim(o):o.rotation_euler=(V(target)*L-o.location).to_track_quat('-Z','Y').to_euler()
 b.ops.object.camera_add(location=(V(cam)+V(target))*L);c=S.camera=b.context.object;aim(c);c.data.type='ORTHO';c.data.ortho_scale=L*zoom;c.data.clip_start=.001
 S.world=b.data.worlds.new('Softbox');S.world.color=(.24,.29,.31)
 for pos,power,width in [((1,-2,3),150,2),((-2,1,1.6),120,1.5),((2,2,.5),40,1)]:
  b.ops.object.light_add(type='AREA',location=V(pos)*L);o=b.context.object;aim(o);o.data.energy=power*L**2;o.data.shape='DISK';o.data.size=width*L
 S.render.engine='CYCLES';S.cycles.samples=6;S.cycles.use_denoising=True;S.render.resolution_x=1280;S.render.resolution_y=720;S.render.resolution_percentage=100
 S.render.filepath=os.path.abspath('pictures/'+file+'.png');b.ops.render.render(write_still=True)
 db=json.load(open('creatures.json')) if os.path.exists('creatures.json') else []
 json.dump([d for d in db if d['file']!=info['file']]+[info],open('creatures.json','w'),indent=2)
exec(open(sys.argv[-1]+'.py',encoding='utf-8-sig').read())

