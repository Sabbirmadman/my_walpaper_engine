import bpy as b
from mathutils import Vector as V
S=b.context.scene
assert S.name=='Creatures'
src=open(P+'studio.py',encoding='utf-8-sig').read()
exec(src.split('b.ops.wm.read_factory_settings')[0]+src[src.index('S=b.context.scene'):src.index('def finish')])
def focus(target,distance,direction):
 space=next(a.spaces.active for a in b.context.screen.areas if a.type=='VIEW_3D')
 r=space.region_3d;r.view_rotation=(-V(direction)).to_track_quat('-Z','Y');r.view_location=target;r.view_distance=distance
 space.shading.type='MATERIAL';space.overlay.show_overlays=False
def start(fileName,size,center,dist,angle):
 global file,L,ob
 file=fileName;L=size
 if b.context.screen.is_animation_playing:b.ops.screen.animation_cancel(restore_frame=False)
 for o in S.objects:
  if o.get('animal') and o.type in {'MESH','ARMATURE'} and not o.name.startswith('Icosphere'):o.hide_set(True)
 ob=b.data.objects.new(file+' study',b.data.meshes.new(file));S.collection.objects.link(ob);ob['animal']=file
 focus(center,dist,angle)
def show(color=False):
 me=ob.data;me.clear_geometry();me.from_pydata([x*L for x in verts],[],faces);me.update()
 me.polygons.foreach_set('use_smooth',[True]*len(ids))
 if color:
  for m in materials:me.materials.append(m)
  me.polygons.foreach_set('material_index',ids)
  me.uv_layers.new().data.foreach_set('uv',np.array(uv,'f').ravel())
def skeleton(name):
 global rig
 b.ops.object.select_all(action='DESELECT')
 globals()['name']=name
 exec('if True:\n'+src[src.index(' ar=b.data.armatures'):src.index(' me=b.data.meshes')]+' ob.parent=rig\n'+src[src.index(' groups={'):src.index(' rig.animation_data_create')],globals())
 rig['animal']=file;rig.show_in_front=True;ar.display_type='STICK'
 space=next(a.spaces.active for a in b.context.screen.areas if a.type=='VIEW_3D')
 space.overlay.show_overlays=True;space.overlay.show_floor=False;space.overlay.show_axis_x=False;space.overlay.show_axis_y=False
def animate(loops,cam,target,zoom,ground=True):
 global clips
 clips=loops
 actions=set(b.data.actions)
 exec('if True:\n'+src[src.index(' rig.animation_data_create'):src.index(' S.frame_start=0')].replace('actions.new(label)','actions.new(file+"_"+label)'),globals())
 acts=set(b.data.actions)-actions
 ar.display_type='STICK';rig.show_in_front=False
 next(a.spaces.active for a in b.context.screen.areas if a.type=='VIEW_3D').overlay.show_overlays=False
 rig.animation_data.action=None
 b.data.libraries.write(P+'source/'+file+'.blend',{rig,ob}|acts,fake_user=True)
 json.dump([file,name,L,[(k,n) for k,n,_ in clips],cam,target,zoom,ground],open(P+file+'.json','w'))
 rig.animation_data.action=next(ac for ac in acts if ac.name.startswith(file+'_'+clips[0][0]))
 S.frame_end=clips[0][1]-1;S.frame_set(0);b.ops.screen.animation_play()

