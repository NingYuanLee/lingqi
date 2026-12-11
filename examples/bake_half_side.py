"""Bake the six requested direct half-side body transitions."""
import cv2
import numpy as np
from bake_upper import ASSETS, SIZE, grid, warp, normalized, load, solver
from rear_leg_rig import standing_world
from refined_grounded_limbs import RefinedGroundedLimbs

SIDE=96
BETWEEN=30
COUNT=8*BETWEEN+2
atlas=np.zeros((((COUNT+3)//4)*SIDE,4*SIDE,4),np.uint8)
parts=load('aligned-rig-parts')
new=cv2.imread(str(ASSETS/'half-side-toe-body-right.png'),cv2.IMREAD_UNCHANGED)
if new is None or new.shape[2] != 4: raise RuntimeError('Missing transparent half-side body')
alpha=new[:,:,3]
y,x=np.where(alpha>60)
new=new[y.min():y.max()+1,x.min():x.max()+1].astype(np.float32)
new[:,:,:3]*=new[:,:,3:]/255
right=cv2.resize(new,(SIZE,SIZE),interpolation=cv2.INTER_AREA)
left=right[:,::-1].copy()
front=normalized(parts,None,12,True)[0]
front_lean_right=normalized(parts,None,13,True)[0]
upper_right=normalized(parts,None,15,True)[0]
upper_left=normalized(parts,None,9,True,True)[0]
lean_left=normalized(parts,None,11,True,True)[0]
outer_source=standing_world(load('direct-down-body'))
outer_rig=RefinedGroundedLimbs(outer_source)
outer_world=outer_rig.compose(outer_source,0.)
outer_right=cv2.resize(outer_world[102:180,56:137],(SIZE,SIZE),interpolation=cv2.INTER_LINEAR)
outer_left=outer_right[:,::-1].copy()

def paw_contacts(image):
    """Bottommost visible toe of each hind paw in normalized coordinates."""
    alpha=image[:,:,3]
    result=[]
    for first,last in ((0,85),(100,175)):
        yy,xx=np.where(alpha[:,first:last]>60)
        if not len(yy): raise ValueError('A hind paw is missing')
        bottom=int(yy.max())
        toes=xx[yy>=bottom-3]+first
        result.append((float(toes.max()),float(bottom)))
    return result

FRONT_CONTACTS=paw_contacts(front)
MIRRORED_FRONT_CONTACTS=paw_contacts(front[:,::-1])

def pin_contacts(image, width, strength=1., reference=FRONT_CONTACTS):
    """Translate each connected paw locally without narrowing or stretching it.

    Contacts are measured in the same fixed world coordinates used by the
    renderer; the heel and leg remain free to flex above the planted toe.
    """
    contacts=paw_contacts(image)
    target=[(96+(x-96)*74/width,y) for x,y in reference]
    x,y=grid[:,:,0],grid[:,:,1]
    coords=grid.copy()
    leg_weight=np.clip((y-137)/25,0,1)
    # Separate the two legs; preserve each paw as a rigid translated patch.
    split=np.clip((x-84)/24,0,1)
    for i,(current,desired) in enumerate(zip(contacts,target)):
        mask=leg_weight*((1-split) if i==0 else split)*strength
        coords[:,:,0]+=mask*(current[0]-desired[0])
        coords[:,:,1]+=mask*(current[1]-desired[1])
    return cv2.remap(image,coords,None,cv2.INTER_LINEAR,borderMode=cv2.BORDER_CONSTANT)

def gray(image):
    return (cv2.cvtColor(image[:,:,:3],cv2.COLOR_BGR2GRAY)+32*(1-image[:,:,3]/255)).clip(0,255).astype(np.uint8)

def morph_contour(start,end,flows,t,blend_color=False):
    """Move both drawings into place and interpolate one solid silhouette."""
    frames=[]
    for source,flow,distance in ((start,flows[0],t),(end,flows[1],1-t)):
        flow=flow.copy()
        magnitude=np.linalg.norm(flow,axis=2,keepdims=True)
        flow*=np.minimum(1,18/np.maximum(1,magnitude))
        coords=grid.copy()
        for _ in range(4): coords=grid-distance*warp(flow,coords)
        frames.append(cv2.remap(source,coords,None,cv2.INTER_LINEAR))
    a,b=frames
    def signed_distance(image):
        mask=(image[:,:,3]>100).astype(np.uint8)
        return cv2.distanceTransform(mask,cv2.DIST_L2,3)-cv2.distanceTransform(1-mask,cv2.DIST_L2,3)
    alpha=np.clip(((1-t)*signed_distance(a)+t*signed_distance(b)+0.6)/1.2,0,1)*255
    aa=a[:,:,3:4]/255; ba=b[:,:,3:4]/255
    ca=a[:,:,:3]/np.maximum(aa,0.001); cb=b[:,:,:3]/np.maximum(ba,0.001)
    # Do not superimpose two different foreleg outlines inside the silhouette.
    # Where both paintings overlap, select one aligned painting; use the
    # other only to fill uncovered contour pixels.
    if blend_color:
        wa=(1-t)*aa; wb=t*ba
        color=(ca*wa+cb*wb)/np.maximum(wa+wb,.001)
    else:
        color=np.where(aa>0.05,ca,cb) if t<0.5 else np.where(ba>0.05,cb,ca)
    result=np.empty_like(a); result[:,:,3]=alpha
    result[:,:,:3]=color*(alpha[:,:,None]/255)
    return result

def put(index,image):
    image=image.copy()
    image[:,:,:3]*=255/np.maximum(1,image[:,:,3:])
    image=cv2.resize(image.clip(0,255),(92,92),interpolation=cv2.INTER_AREA).round().astype(np.uint8)
    row,col=divmod(index,4)
    atlas[row*SIDE+2:row*SIDE+94,col*SIDE+2:col*SIDE+94]=image

for edge,(start,end) in enumerate([(front,right),(upper_right,right),(front,left),(upper_left,left),(outer_right,right),(outer_left,left),
                                  (front_lean_right,right),(lean_left,left)]):
    midpoint=front_lean_right if edge==0 else front_lean_right[:,::-1].copy()
    pairs=[(start,midpoint),(midpoint,end)] if edge in (0,2) else [(start,end)]
    all_flows=[]
    for first,last in pairs:
        flows=[solver.calc(gray(first),gray(last),None),solver.calc(gray(last),gray(first),None)]
        all_flows.append([cv2.GaussianBlur(flow,(0,0),5) for flow in flows])
    for k in range(1,BETWEEN+1):
        progress=k/(BETWEEN+1)
        t=progress*progress*(3-2*progress) if edge in (0,2) else progress
        if edge in (0,2):
            stage=min(int(t*2),1)
            phase=t*2-stage
            frame=morph_contour(*pairs[stage],all_flows[stage],phase)
        elif edge in (1,3,4,5,6,7):
            frame=morph_contour(start,end,all_flows[0],t,blend_color=True)
        else:
            flows=all_flows[0]
            reverse=t>0.5
            source=end if reverse else start
            flow=flows[int(reverse)].copy()
            magnitude=np.linalg.norm(flow,axis=2,keepdims=True)
            flow*=np.minimum(1,18/np.maximum(1,magnitude))
            distance=1-t if reverse else t
            coords=grid.copy()
            for _ in range(4): coords=grid-distance*warp(flow,coords)
            frame=cv2.remap(source,coords,None,cv2.INTER_LINEAR)
        # 00 starts with both contact points planted. Other neighboring poses
        # may have their own feet, so converge to the same contact at 01/09.
        is_left=edge in (2,3,5,7)
        if is_left: frame=frame[:,::-1].copy()
        base_width={0:74,1:69,2:74,3:69,4:81,5:81,6:74,7:74}[edge]
        width=base_width*(1-progress)+78*progress
        reference=MIRRORED_FRONT_CONTACTS if is_left else FRONT_CONTACTS
        for _ in range(3 if edge in (0,2) else 1):
            frame=pin_contacts(frame,width,1. if edge in (0,2) else t,reference)
        if is_left: frame=frame[:,::-1].copy()
        index=edge*BETWEEN+k-1 if edge<6 else 6*BETWEEN+2+(edge-6)*BETWEEN+k-1
        put(index,frame)
left=pin_contacts(right,78,reference=MIRRORED_FRONT_CONTACTS)[:,::-1].copy()
right=pin_contacts(right,78)
put(6*BETWEEN,right)
put(6*BETWEEN+1,left)
assert cv2.imwrite(str(ASSETS/'half-side-transitions.png'),atlas)
