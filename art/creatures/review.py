import bpy as b,sys,json,os,struct
from mathutils import Vector as V
file=sys.argv[-1]
file,name,L,clips,cam,target,zoom,ground=json.load(open(file+'.json'))
span=2
b.ops.wm.read_factory_settings(use_empty=True)
S=b.context.scene
import shutil
shutil.copyfile('source/'+file+'.blend','study.blend')
with b.data.libraries.load(os.path.abspath('study.blend')) as (a,d):
 d.objects=a.objects;d.actions=a.actions
for o in d.objects:
 S.collection.objects.link(o)
 if o.type=='ARMATURE':rig=o
for ac in d.actions:
 ac.name=ac.name.split('_')[-1].split('.')[0];ac.use_fake_user=True
S.frame_start=0;S.frame_end=max(k[1] for k in clips)
S.render.fps=24
for q in rig.pose.bones:q.matrix_basis.identity()
b.context.view_layer.update()
src=open('studio.py',encoding='utf-8-sig').read()
exec('if True:\n'+src[src.index(' path=os.path.abspath'):src.index('exec(open')])
