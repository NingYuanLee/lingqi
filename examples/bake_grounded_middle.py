"""Build the 04–06 grounded body cels in one world-coordinate canvas."""
import cv2
import numpy as np
from bake_upper import ASSETS, normalized, load, solver, grid, warp
from refined_grounded_limbs import RefinedGroundedLimbs, grounded_art

SIDE=96
N=30
COUNT=14*N+6
sheet=np.zeros((((COUNT+3)//4)*SIDE,4*SIDE,4),np.uint8)
parts=load('aligned-rig-parts')

def read_sprite(name):
    image=cv2.imread(str(ASSETS/name),cv2.IMREAD_UNCHANGED)
    y,x=np.where(image[:,:,3]>60)
    image=image[y.min():y.max()+1,x.min():x.max()+1].astype(np.float32)
    image[:,:,:3]*=image[:,:,3:]/255
    return image

def aligned_sprites(names):
    """Crop same-sized key drawings with one shared crop, preserving scale."""
    images=[cv2.imread(str(ASSETS/name),cv2.IMREAD_UNCHANGED) for name in names]
    if any(image is None or image.shape!=images[0].shape for image in images):
        raise ValueError('Step keys need the same canvas size')
    mask=np.maximum.reduce([image[:,:,3] for image in images])>60
    y,x=np.where(mask); crop=np.s_[y.min():y.max()+1,x.min():x.max()+1]
    result=[]
    for image in images:
        image=image[crop].astype(np.float32)
        image[:,:,:3]*=image[:,:,3:]/255
        result.append(image)
    return result

def world(image,left,top,width,height):
    out=np.zeros((192,192,4),np.float32)
    width,height=round(width),round(height)
    left,top=round(left),round(top)
    tile=cv2.resize(image,(width,height),interpolation=cv2.INTER_AREA)
    out[top:top+height,left:left+width]=tile
    return out

def sprite_tile(atlas, index):
    y,x=divmod(index,4)
    tile=atlas[y*96+2:y*96+94,x*96+2:x*96+94].astype(np.float32)
    tile[:,:,:3]*=tile[:,:,3:]/255
    return tile

front=normalized(parts,None,12,True)[0]
side_atlas=load('half-side-transitions')
side_r=sprite_tile(side_atlas,180)
side_l=sprite_tile(side_atlas,181)
standing=world(front,59,102,74,78)
side_right=world(side_r,57,102,78,78)
side_left=world(side_l,57,102,78,78)
# Start with the established 17 standing painting and world placement.
# The separated legs are applied before packing the held 17/25 endpoints.
down_atlas=load('direct-down-body')
down_endpoint_base=(3*(9-1)+9*(3-1))*N
outer_right_stand=world(sprite_tile(down_atlas,down_endpoint_base+8*3+2),56,102,81,78)
outer_right_torso_source=outer_right_stand.copy()
rear_rig=RefinedGroundedLimbs(outer_right_stand)
outer_right_stand=rear_rig.compose(outer_right_stand,0.)
outer_left_stand=outer_right_stand[:,::-1].copy()
# 26/32 are the settled upright upper-neighbour cels, rendered at the same
# width, height, mirroring, and ground baseline as the live renderer.
upper_left_stand=world(normalized(parts,None,9,True,True)[0],62,102,69,78)
upper_right_stand=world(normalized(parts,None,15,True)[0],62,102,69,78)
front_ground=world(read_sprite('ground-front-body.png'),58,128,76,52)
front_between=world(read_sprite('ground-front-inbetween.png'),59,115,74,65)
outer_front=world(read_sprite('ground-outer-front-knees.png'),54,130,84,50)
right_front_middle=world(read_sprite('ground-side-front-mid.png'),63,121,84,59)
left_front_middle=right_front_middle[:,::-1].copy()
right_side_turn=world(read_sprite('ground-side-turn-inbetween.png'),66,118,90,64)
left_side_turn=right_side_turn[:,::-1].copy()
right_forepaw_lift=world(read_sprite('ground-side-forepaw-lift.png'),67,116,93,67)
left_forepaw_lift=right_forepaw_lift[:,::-1].copy()
# The user-selected four-leg reference is the grounded endpoint. Keep its
# proportions; the placement is shared by its mirrored left counterpart.
right_ground=grounded_art()
left_ground=right_ground[:,::-1].copy()
right_early=world(read_sprite('ground-lean-early.png'),60,105,82,75)
right_quarter=world(read_sprite('ground-lean-quarter.png'),61,107,85,73)
right_middle=world(read_sprite('ground-lean-middle.png'),62,108,87,72)
right_late=world(read_sprite('ground-lean-late.png'),64,110,91,70)
left_early=right_early[:,::-1].copy()
left_quarter=right_quarter[:,::-1].copy()
left_middle=right_middle[:,::-1].copy()
left_late=right_late[:,::-1].copy()
right_kneel_prep=world(read_sprite('outer-kneel-near-back-prep-rounded-paw.png'),57,102,83,78)
right_kneel_lift=world(read_sprite('outer-kneel-near-back-lift-single-paw.png'),56,104,87,76)
right_kneel_land=world(read_sprite('outer-kneel-near-back-land-single-paw.png'),64,110,91,70)
left_kneel_prep=right_kneel_prep[:,::-1].copy()
left_kneel_lift=right_kneel_lift[:,::-1].copy()
left_kneel_land=right_kneel_land[:,::-1].copy()
step_first,step_second=aligned_sprites(['outer-upright-step-first.png','outer-upright-step-second.png'])
right_step_first=world(step_first,58,102,76,78)
right_step_second=world(step_second,58,102,76,78)
left_step_first=right_step_first[:,::-1].copy()
left_step_second=right_step_second[:,::-1].copy()

def toe(image, left=False):
    # Opposite-side rear toe, independent of the forward forepaws.
    alpha=image[:,:,3]
    start,end=(98,128) if left else (64,94)
    y,x=np.where(alpha[155:188,start:end]>60)
    if not len(y): raise ValueError('Rear toe is missing')
    y=y+155; x=x+start
    bottom=int(y.max())
    bottom_x=x[y>=bottom-3]
    return (int(bottom_x.min()) if left else int(bottom_x.max()),bottom)

def pin_toe(image,target,left=False):
    current=toe(image,left)
    x,y=grid[:,:,0],grid[:,:,1]
    center=target[0]
    radius=np.abs(x-center)
    horizontal=np.clip((22-radius)/6,0,1)
    vertical=np.clip((y-158)/10,0,1)
    weight=horizontal*vertical
    coords=grid.copy()
    coords[:,:,0]+=weight*(current[0]-target[0])
    coords[:,:,1]+=weight*(current[1]-target[1])
    return cv2.remap(image,coords,None,cv2.INTER_LINEAR,borderMode=cv2.BORDER_CONSTANT)

right_anchor=toe(side_right)
left_anchor=toe(side_left,True)
right_ground=pin_toe(right_ground,right_anchor)
left_ground=pin_toe(left_ground,left_anchor,True)
right_early=pin_toe(right_early,right_anchor)
right_quarter=pin_toe(right_quarter,right_anchor)
right_middle=pin_toe(right_middle,right_anchor)
right_late=pin_toe(right_late,right_anchor)
left_early=pin_toe(left_early,left_anchor,True)
left_quarter=pin_toe(left_quarter,left_anchor,True)
left_middle=pin_toe(left_middle,left_anchor,True)
left_late=pin_toe(left_late,left_anchor,True)

def gray(image):
    return (cv2.cvtColor(image[:,:,:3],cv2.COLOR_BGR2GRAY)+32*(1-image[:,:,3]/255)).clip(0,255).astype(np.uint8)

def bell_center(image):
    b,g,r,a=image.transpose(2,0,1)
    mask=(r>155)&(g>100)&(g>b*1.55)&(r>g*1.08)&(a>180)&(grid[:,:,1]<145)
    yy,xx=np.where(mask)
    if not len(xx): raise ValueError('Missing collar landmark')
    return (float(np.median(xx)),float(np.median(yy)))

def keep_rear_contact(frame, planted, left):
    # Replace the registered hind-quarter drawing; planted must be the
    # CURRENT pose, never the unchanged standing leg throughout the action.
    x,y=grid[:,:,0],grid[:,:,1]
    # Cover the full planted rear-foot area, including the partially hidden
    # far paw; clipping the patch between the feet leaves a flat white sliver.
    x0,x1=(69,137) if left else (55,123)
    horizontal=np.clip(np.minimum(x-x0,x1-x)/3,0,1)
    vertical=np.clip((y-152)/10,0,1)
    weight=(horizontal*vertical)[:,:,None]
    return frame*(1-weight)+planted*weight

def morph_contour(first, last, forward, backward, phase, single_painting=False, joints=None, soft_endpoints=False):
    """Warp both keys to this instant and interpolate one opaque silhouette.

    Blending their alpha directly produces two translucent paws and collars.
    Signed-distance interpolation instead keeps one solid contour while the
    local colors move between already aligned images.
    """
    warped=[]
    for source_id,(source,flow,distance) in enumerate(((first,forward,phase),(last,backward,1-phase))):
        flow=flow.copy()
        length=np.linalg.norm(flow,axis=2,keepdims=True)
        flow*=np.minimum(1,20/np.maximum(1,length))
        coords=grid.copy()
        for _ in range(4): coords=grid-distance*warp(flow,coords)
        if joints:
            # Register anatomical landmarks before interpolating contours.
            # The paw is translated rigidly; correction fades up the ankle.
            for joint in joints:
                a,b,radii,lift=joint[:4]
                a,b=np.array(a),np.array(b)
                target=np.array(joint[4],dtype=float) if len(joint)>4 else a*(1-phase)+b*phase
                target[1]-=lift*np.sin(np.pi*phase)**2
                origin=(a,b)[source_id]
                rel=grid-target
                radius=np.sqrt(np.sum((rel/np.array(radii))**2,axis=2))
                weight=np.clip((1.65-radius)/0.65,0,1)
                rigid=grid+origin-target
                coords=coords*(1-weight[:,:,None])+rigid*weight[:,:,None]
        warped.append(cv2.remap(source,coords.astype(np.float32),None,cv2.INTER_LINEAR))
    a,b=warped
    def distance(image):
        mask=(image[:,:,3]>100).astype(np.uint8)
        return (cv2.distanceTransform(mask,cv2.DIST_L2,3)
                -cv2.distanceTransform(1-mask,cv2.DIST_L2,3))
    signed=(1-phase)*distance(a)+phase*distance(b)
    alpha=np.clip((signed+0.6)/1.2,0,1)*255
    if soft_endpoints:
        # Keep the original painted edge near each key. A binary silhouette
        # at the final instant otherwise pops back to the softer held cel.
        q=np.clip(min(phase,1-phase)/.18,0,1)
        q=q*q*(3-2*q)
        endpoint_alpha=a[:,:,3] if phase<.5 else b[:,:,3]
        alpha=endpoint_alpha*(1-q)+alpha*q
    aa=a[:,:,3:4]/255
    ba=b[:,:,3:4]/255
    ca=a[:,:,:3]/np.maximum(aa,0.001)
    cb=b[:,:,:3]/np.maximum(ba,0.001)
    if single_painting:
        color=np.where(aa>0.05,ca,cb) if phase<0.5 else np.where(ba>0.05,cb,ca)
    else:
        wa=(1-phase)*aa; wb=phase*ba
        color=(ca*wa+cb*wb)/np.maximum(wa+wb,0.001)
    result=np.empty_like(a)
    result[:,:,3]=alpha
    result[:,:,:3]=color*(alpha[:,:,None]/255)
    return result

def put(index,image):
    image=image.copy()
    image[:,:,:3]*=255/np.maximum(1,image[:,:,3:])
    image=cv2.resize(image.clip(0,255),(SIDE,SIDE),interpolation=cv2.INTER_AREA).round().astype(np.uint8)
    row,col=divmod(index,4)
    sheet[row*SIDE:(row+1)*SIDE,col*SIDE:(col+1)*SIDE]=image

def plant_paw(frame, source, center, radius=14):
    """Keep a complete painted paw rigid; blend only above the ankle."""
    x,y=grid[:,:,0],grid[:,:,1]
    weight=np.clip((radius-np.abs(x-center))/3,0,1)*np.clip((y-163)/7,0,1)
    return frame*(1-weight[:,:,None])+source*weight[:,:,None]

def replace_lower_paw(frame, source, x0, x1):
    """Replace its old footprint too, not just paint at the destination."""
    x,y=grid[:,:,0],grid[:,:,1]
    weight=np.clip(np.minimum(x-x0,x1-x)/3,0,1)*np.clip((y-163)/7,0,1)
    return frame*(1-weight[:,:,None])+source*weight[:,:,None]

def left_near_contact(frame,amount=2.):
    # Half-side left artwork has a two-world-unit asymmetric toe calibration.
    # Keep the approved (103,179) contact instead of blindly mirroring the
    # right toe to (101,179). The fixed far support at x=81 stays untouched.
    x,y=grid[:,:,0],grid[:,:,1]
    weight=np.clip(np.minimum(x-99,136-x)/2,0,1)*np.clip((y-155)/15,0,1)
    coords=grid.copy(); coords[:,:,0]-=weight*amount
    return cv2.remap(frame,coords,None,cv2.INTER_LINEAR,borderMode=cv2.BORDER_CONSTANT)

# Use the same planted foot at the endpoint as in the adjoining frames, so
# arriving at the held pose does not replace the paw in a single frame.
# The redrawn complete limbs replace the old standing-foot patch. The
# independent support layer owns the planted foot and its occlusion.
right_ground_torso_source=right_ground.copy()
left_ground_torso_source=left_ground.copy()
right_ground=rear_rig.compose(right_ground,1.)
left_ground=rear_rig.compose(left_ground[:,::-1],1.)[:,::-1].copy()
left_ground=left_near_contact(left_ground)
edges=[(standing,front_ground),(side_right,right_ground),(right_ground,front_ground),
       (front_ground,left_ground),(side_left,left_ground)]
for edge,(start,end) in enumerate(edges):
    staged=edge in (1,4)
    if staged:
        early,quarter,middle,late=(left_early,left_quarter,left_middle,left_late) if edge==4 else (right_early,right_quarter,right_middle,right_late)
        pairs=[(start,early),(early,quarter),(quarter,middle),(middle,late),(late,end)]
    elif edge==0:
        pairs=[(start,front_between),(front_between,end)]
    elif edge==2:
        pairs=[(start,right_front_middle),(right_front_middle,end)]
    elif edge==3:
        pairs=[(start,left_front_middle),(left_front_middle,end)]
    else:
        pairs=[(start,end)]
    pair_flows=[]
    for first,last in pairs:
        flows=[solver.calc(gray(first),gray(last),None),solver.calc(gray(last),gray(first),None)]
        pair_flows.append([cv2.GaussianBlur(flow,(0,0),4) for flow in flows])
    if staged:
        contact_flows=[solver.calc(gray(start),gray(end),None),solver.calc(gray(end),gray(start),None)]
        contact_flows=[cv2.GaussianBlur(flow,(0,0),4) for flow in contact_flows]
    for k in range(1,N+1):
        t=(k-1)/(N-1) if staged else k/(N+1)
        if staged:
            progress=t*t*(3-2*t)*5
            stage=min(int(progress),4); phase=progress-stage
        elif edge in (0,2,3):
            progress=t*t*(3-2*t)*2
            stage=min(int(progress),1); phase=progress-stage
        else:
            stage=0; phase=t
        first,last=pairs[stage]
        if staged or edge in (0,2,3):
            frame=morph_contour(first,last,*pair_flows[stage],phase,
                                single_painting=edge in (0,2,3),soft_endpoints=staged)
        else:
            reverse=phase>.5
            flow=pair_flows[stage][int(reverse)].copy()
            length=np.linalg.norm(flow,axis=2,keepdims=True)
            flow*=np.minimum(1,20/np.maximum(1,length))
            coords=grid.copy(); distance=1-phase if reverse else phase
            for _ in range(4): coords=grid-distance*warp(flow,coords)
            frame=cv2.remap(last if reverse else first,coords,None,cv2.INTER_LINEAR)
        if staged:
            # The front-lean staging and the rear knee bend share a clock.
            # Register the paws rigidly but allow the upper leg painting to
            # reach its new shape. Copying start here froze the whole leg and
            # caused a large one-frame jump when the held ground cel appeared.
            phase=t*t*(3-2*t)
            near=(80.,175.) if edge==1 else (112.,175.)
            far=(111.,175.) if edge==1 else (81.,175.)
            contact=morph_contour(start,end,*contact_flows,phase,
                joints=[(near,near,(12.,8.),0.),(far,far,(10.,8.),0.)],soft_endpoints=True)
            frame=keep_rear_contact(frame,contact,edge==4)
            if k==1: frame=start.copy()
            elif k==N: frame=end.copy()
        put(edge*N+k-1,frame)
for i,frame in enumerate((right_ground,front_ground,left_ground)):
    put(5*N+i,frame)
# Additional strips: front 05 -> 21, right 20 -> 21, and 21 -> left 22.
# Existing 03–07 strip and endpoint indices are intentionally unchanged.
for edge,(start,end) in enumerate(((front_ground,outer_front),
                                   (right_front_middle,outer_front),
                                   (outer_front,left_front_middle))):
    flows=[solver.calc(gray(start),gray(end),None),solver.calc(gray(end),gray(start),None)]
    flows=[cv2.GaussianBlur(flow,(0,0),4) for flow in flows]
    for k in range(1,N+1):
        t=k/(N+1)
        t=t*t*(3-2*t)
        put(5*N+3+edge*N+k-1,morph_contour(start,end,*flows,t,single_painting=True))
put(8*N+3,outer_front)
# Dedicated 30-frame strips for the two adjacent side-to-front arcs.
def held_tile(index):
    row,col=divmod(index,4)
    return sheet[row*SIDE:(row+1)*SIDE,col*SIDE:(col+1)*SIDE].copy()

def held_world(index):
    image=held_tile(index).astype(np.float32)
    image[:,:,:3]*=image[:,:,3:]/255
    return cv2.resize(image,(192,192),interpolation=cv2.INTER_NEAREST)

# Match the ACTUAL held 03/04/06/07 cels, including the legacy midpoint's
# precise sampling. Turn the torso through most of the timeline; lifting
# and landing the paw must not consume most of the angular change's frames.
for edge,(start_id,end_id) in enumerate(((5*N,2*N+15),(3*N+15,5*N+2))):
    keys=(held_world(start_id),right_forepaw_lift,right_side_turn,held_world(end_id)) if edge==0 else \
         (held_world(start_id),left_side_turn,left_forepaw_lift,held_world(end_id))
    pairs=list(zip(keys,keys[1:]))
    flows=[]
    for first,last in pairs:
        pair=[solver.calc(gray(first),gray(last),None),solver.calc(gray(last),gray(first),None)]
        flows.append([cv2.GaussianBlur(flow,(0,0),4) for flow in pair])
    def arc_frame(stage,phase):
        # Shoulder stays attached; the outer paw follows an explicit small
        # lifted arc rather than changing position at the texture swap.
        shoulders=[(137.,144.),(135.,143.),(128.,145.),(119.,146.)]
        paws=[(143.,178.),(137.,171.),(130.,177.),(119.,176.)]
        if edge==1:
            shoulders=[(191-x,y) for x,y in shoulders[::-1]]
            paws=[(191-x,y) for x,y in paws[::-1]]
        joints=[(shoulders[stage],shoulders[stage+1],(10.,10.),0.),
                (paws[stage],paws[stage+1],(7.,6.),1.5),
                (bell_center(pairs[stage][0]),bell_center(pairs[stage][1]),(12.,10.),0.)]
        return morph_contour(*pairs[stage],*flows[stage],phase,joints=joints,soft_endpoints=True)

    # Parameterize by visible motion, not by reference-image count. Each
    # large body turn receives more cels; small lift/settle movements receive
    # fewer. Sampling a dense path first prevents one key pair consuming
    # only a few frames and popping into the final side pose.
    positions=[0.]; distances=[0.]
    previous=cv2.GaussianBlur(keys[0],(0,0),1.)
    for stage in range(len(pairs)):
        for sample in range(1,41):
            phase=sample/40
            current=cv2.GaussianBlur(arc_frame(stage,phase),(0,0),1.)
            diff=np.abs(current-previous)
            distances.append(distances[-1]+float(diff[:,:,:3].sum()+2*diff[:,:,3].sum()))
            positions.append(stage+phase)
            previous=current
    for k in range(1,N+1):
        t=(k-1)/(N-1)
        position=float(np.interp(t*t*(3-2*t)*distances[-1],distances,positions))
        stage=min(int(position),len(pairs)-1); phase=position-stage
        index=8*N+4+edge*N+k-1
        put(index,arc_frame(stage,phase))
        if k in (1,N):
            row,col=divmod(index,4)
            sheet[row*SIDE:(row+1)*SIDE,col*SIDE:(col+1)*SIDE]=held_tile(start_id if k==1 else end_id)
# Two direct outer-neighbour strips. The same cel sequence runs backward on
# return; it never routes through middle-ring 01/02 or 09/08.
for edge,end in enumerate((right_ground_torso_source,left_ground_torso_source[:,::-1])):
    # Morph only the torso. Both rear legs are independent of optical flow;
    # the near leg's hip/knee/ankle drive the occlusion of the complete far leg.
    keys=[rear_rig.torso(key) for key in (outer_right_torso_source,
          right_kneel_prep,right_kneel_lift,right_kneel_land,end)]
    pairs=list(zip(keys,keys[1:])); flows=[]
    for first,last in pairs:
        pair=[solver.calc(gray(first),gray(last),None),solver.calc(gray(last),gray(first),None)]
        flows.append([cv2.GaussianBlur(flow,(0,0),4) for flow in pair])
    for k in range(1,N+1):
        t=(k-1)/(N-1); q=t*t*(3-2*t)*len(pairs)
        stage=min(int(q),len(pairs)-1); phase=q-stage
        frame=morph_contour(*pairs[stage],*flows[stage],phase,
            joints=[(bell_center(pairs[stage][0]),bell_center(pairs[stage][1]),(12.,10.),0.)],
            soft_endpoints=True)
        frame=rear_rig.compose_clean(frame,t)
        if k==1: frame=outer_right_stand.copy()
        elif k==N: frame=rear_rig.compose(end,1.)
        if edge==1:
            frame=frame[:,::-1].copy()
            frame=left_near_contact(frame,2.*t*t*(3-2*t))
        put(10*N+4+edge*N+k-1,frame)
# Direct outer upper-neighbour standing turns, 26 -> 25 and 32 -> 17.
for edge in range(2):
    # Normalize to face right while authoring the contacts, then mirror back.
    # First the far paw takes a step while the near paw supports. Only after
    # the far paw lands does the near paw lift; they do not slide together.
    start=upper_left_stand[:,::-1].copy() if edge==0 else upper_right_stand
    end=outer_left_stand[:,::-1].copy() if edge==0 else outer_right_stand
    first=replace_lower_paw(right_step_first,start,66.,107.)
    landed=replace_lower_paw(first,end,101.,126.)
    second=replace_lower_paw(right_step_second,end,98.,126.)
    keys=[start,first,landed,second,end]
    near=[(93.,174.),(93.,174.),(93.,174.),(77.,168.),(88.,175.)]
    far=[(110.,171.),(116.,168.),(111.,175.),(111.,175.),(111.,175.)]
    pairs=list(zip(keys,keys[1:])); flows=[]
    for first,last in pairs:
        pair=[solver.calc(gray(first),gray(last),None),solver.calc(gray(last),gray(first),None)]
        flows.append([cv2.GaussianBlur(flow,(0,0),4) for flow in pair])
    for k in range(1,N+1):
        t=k/(N+1); q=t*t*(3-2*t)*len(pairs)
        stage=min(int(q),len(pairs)-1); phase=q-stage
        frame=morph_contour(*pairs[stage],*flows[stage],phase,
            joints=[(near[stage],near[stage+1],(11.,7.),0.),
                    (far[stage],far[stage+1],(8.,7.),0.),
                    (bell_center(pairs[stage][0]),bell_center(pairs[stage][1]),(12.,10.),0.)])
        frame=plant_paw(frame,start,93.) if stage<2 else plant_paw(frame,end,111.,12)
        if edge==0: frame=frame[:,::-1].copy()
        put(12*N+4+edge*N+k-1,frame)
# Held 17/25 use the same world canvas and sampling as their transition cels.
# Drawing them through the old independently scaled viewport moves the foot
# by a fraction of a screen pixel even with identical underlying artwork.
put(14*N+4,outer_right_stand)
put(14*N+5,outer_left_stand)
assert cv2.imwrite(str(ASSETS/'grounded-middle-transitions.png'),sheet)
print('rear anchors:',right_anchor,left_anchor,'ground endpoints:',toe(right_ground),toe(left_ground,True))
